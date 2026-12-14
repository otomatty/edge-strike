// Wrangler のローカル実行専用。通信形式は shared/src/protocol.rs のバージョン 0。
import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import test from "node:test";

const hello = Uint8Array.of(1, 0, 0);
const ping = new Uint8Array(13);
ping[0] = 3;
const input = new Uint8Array(30);
input[0] = 2;
input[1] = 1;

function room(t) {
  const path = "127.0.0.1:8787/room/check-" + randomUUID();
  return {
    async info() {
      const response = await fetch("http://" + path + "/info", { signal: t.signal });
      assert.equal(response.status, 200);
      return response.json();
    },
    async connect(query = "") {
      const ws = new WebSocket("ws://" + path + "/ws" + query);
      ws.binaryType = "arraybuffer";
      t.after(() => ws.close());
      const received = [];
      ws.onmessage = e => received.push(new Uint8Array(e.data));
      const closed = new Promise(resolve => {
        ws.addEventListener("close", event => resolve(event.code), { once: true });
      });
      await once(ws, "open", { signal: t.signal });
      return { ws, received, closed };
    },
  };
}

test("確認前のメッセージは参加枠を取らず、配信を始めない", { timeout: 10_000 }, async t => {
  const server = room(t);
  for (const [data, code] of [
    [Uint8Array.of(1, 1, 0), 4000],
    [Uint8Array.of(1), 4001],
    ["text", 4001],
    [input, 4002],
    [ping, 4002],
  ]) {
    const client = await server.connect();
    client.ws.send(data);
    assert.equal(await client.closed, code);
    assert.deepEqual(client.received, []);
  }
  const info = await server.info();
  assert.equal(info.players, 0);
  assert.equal(info.tick, 0);
  assert.equal(info.inputs_received, 0);
});

test("最初に確認できた接続が設定を決め、期限後も参加者だけが残る", { timeout: 40_000 }, async t => {
  const server = room(t);
  const start = performance.now();
  const pending = await server.connect("?tick_hz=30");
  const client = await server.connect("?tick_hz=60");
  const empty = await server.info();
  assert.equal(empty.players, 0);
  assert.equal(empty.tick, 0);
  assert.deepEqual(client.received, []);

  client.ws.send(hello);
  await once(client.ws, "message", { signal: t.signal });
  assert.deepEqual(client.received[0], Uint8Array.of(0x81, 0, 0, 0, 0, 60, 16));
  client.ws.send(input);
  // Wrangler 経由では切断通知を受けてから TCP が閉じるまでに時間がかかる。
  await t.waitFor(() => assert.notEqual(pending.ws.readyState, WebSocket.OPEN), { timeout: 15_000 });
  const elapsed = performance.now() - start;
  t.diagnostic("切断開始まで " + Math.round(elapsed) + " ms");
  assert.ok(elapsed >= 9_900);
  assert.deepEqual(pending.received, []);
  const info = await server.info();
  assert.equal(info.players, 1);
  assert.equal(info.inputs_received, 1);
  assert.equal(info.tick_hz, 60);
  assert.ok(client.received.some(frame => frame[0] === 0x82));

  client.ws.send(ping);
  await t.waitFor(() => assert.ok(client.received.some(frame => frame[0] === 0x83)));
  client.ws.send(hello);
  assert.equal(await client.closed, 4002);
  assert.equal((await server.info()).players, 0);
  assert.equal(await pending.closed, 4002);
});

test("確認待ちの間に満員になったら参加を断る", { timeout: 10_000 }, async t => {
  const server = room(t);
  const waiting = await server.connect();
  for (let id = 0; id < 16; id++) {
    const client = await server.connect();
    client.ws.send(hello);
    await once(client.ws, "message", { signal: t.signal });
    assert.deepEqual(client.received[0], Uint8Array.of(0x81, 0, 0, id, 0, 30, 16));
  }
  waiting.ws.send(hello);
  assert.equal(await waiting.closed, 4003);
  assert.deepEqual(waiting.received, []);
  assert.equal((await server.info()).players, 16);
});
