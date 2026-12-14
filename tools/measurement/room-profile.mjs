// Node.js の実行スレッドで WASM 版の Room を反復計測する。入出力はすべてローカル。
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ticks = 900;
const pairs = 12;
// 短い条件は CPU 時間の記録単位より十分長くなるよう、同じ長さの試合をまとめる。
const loads = [[0, 256], [200, 3], [1000, 1], [4096, 1]];

function median(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const half = Math.floor(sorted.length / 2);
  return (sorted[half] + sorted[sorted.length - half - 1]) / 2;
}

export function summarize(samples) {
  // 各組の差を取ってから中央値を計算する。同じ時間帯の負荷変動を相殺するため。
  assert.ok(samples.length > 0);
  const deltas = samples.map(({ plain, rewind }) => {
    assert.ok(Number.isFinite(plain) && plain > 0 && Number.isFinite(rewind) && rewind > 0);
    return rewind - plain;
  });
  return {
    plainUs: median(samples.map((s) => s.plain)),
    rewindUs: median(samples.map((s) => s.rewind)),
    deltaUs: median(deltas),
    deltaMinUs: Math.min(...deltas),
    deltaMaxUs: Math.max(...deltas),
    positivePairs: deltas.filter((delta) => delta > 0).length,
  };
}

export function measureBatch(run, expected, repeats, usage = process.threadCpuUsage) {
  assert.ok(Number.isSafeInteger(repeats) && repeats > 0);
  let consistent = true;
  const start = usage();
  for (let i = 0; i < repeats; i++) {
    if (run() !== expected) consistent = false;
  }
  const cpu = usage(start);
  assert.ok(consistent, "同じ入力に対する配信結果が変わりました");
  const micros = cpu.user + cpu.system;
  assert.ok(Number.isFinite(micros) && micros > 0, "CPU 時間の記録単位を下回りました");
  return micros / (ticks * repeats);
}

function scenario(module, rays, rewind, repeats) {
  const { memory, edge_profile_ticks: run, edge_profile_room_bytes: roomBytes } =
    new WebAssembly.Instance(module).exports;
  const before = memory.buffer.byteLength;
  const execute = () => run(rays, rewind, ticks);
  const expected = execute();
  const warmed = memory.buffer.byteLength;
  return {
    measure() {
      return measureBatch(execute, expected, repeats);
    },
    memory() {
      return { roomBytes: roomBytes(), before, warmed, after: memory.buffer.byteLength };
    },
  };
}

async function profile(path) {
  if (typeof process.threadCpuUsage !== "function") {
    throw new Error("process.threadCpuUsage を利用できる Node.js が必要です（24.22.3 で確認）");
  }
  const module = await WebAssembly.compile(await readFile(path));
  assert.deepEqual(WebAssembly.Module.imports(module), [], "単独で実行できる WASM が必要です");
  const conditions = loads.map(([rays, repeats]) => ({
    rays,
    repeats,
    plain: scenario(module, rays, 0, repeats),
    rewind: scenario(module, rays, 6, repeats),
    samples: [],
  }));
  for (let i = 0; i < pairs; i++) {
    const order = i % 2 === 0 ? conditions : [...conditions].reverse();
    for (const condition of order) {
      const sample = {};
      for (const key of i % 2 === 0 ? ["plain", "rewind"] : ["rewind", "plain"]) {
        sample[key] = condition[key].measure();
      }
      condition.samples.push(sample);
    }
  }
  return {
    node: process.version,
    ticks,
    pairs,
    results: conditions.map(({ rays, repeats, plain, rewind, samples }) => ({
      rays,
      repeats,
      summary: summarize(samples),
      memory: { plain: plain.memory(), rewind: rewind.memory() },
      samples,
    })),
  };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const path = process.argv[2] ?? "target/wasm32-unknown-unknown/release/examples/room_profile.wasm";
  console.log(JSON.stringify(await profile(path), null, 2));
}
