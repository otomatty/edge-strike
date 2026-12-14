import assert from "node:assert/strict";
import test from "node:test";
import { measureBatch, summarize } from "./room-profile.mjs";

test("CPU 時間を反復分も含めた総ティック数で割る", () => {
  let calls = 0;
  const usage = () => ({ user: 5000, system: 400 });
  const run = () => { calls++; return 7; };
  assert.equal(measureBatch(run, 7, 3, usage), 2);
  assert.equal(calls, 3);
});

test("計測できなかった時間、途中の計算結果の違い、不正な反復数を検出する", () => {
  const usage = () => ({ user: 1, system: 0 });
  assert.throws(() => measureBatch(() => 1, 1, 3, () => ({ user: 0, system: 0 })));
  const results = [4, 5, 4];
  assert.throws(() => measureBatch(() => results.shift(), 4, 3, usage));
  assert.throws(() => measureBatch(() => 1, 1, 0, usage));
});

test("条件ごとの中央値の差と、対応する計測の差の中央値を区別する", () => {
  const samples = [
    { plain: 10, rewind: 14 },
    { plain: 100, rewind: 101 },
    { plain: 20, rewind: 19 },
    { plain: 30, rewind: 37 },
  ];
  assert.deepEqual(summarize(samples), {
    plainUs: 25,
    rewindUs: 28,
    deltaUs: 2.5,
    deltaMinUs: -1,
    deltaMaxUs: 7,
    positivePairs: 3,
  });
});

test("不完全な計測や計測値が正でない組を拒否する", () => {
  for (const samples of [[], [{ plain: 3 }], [{ plain: 0, rewind: 10 }], [{ plain: 2, rewind: NaN }]]) {
    assert.throws(() => summarize(samples));
  }
});
