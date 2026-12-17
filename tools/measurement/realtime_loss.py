#!/usr/bin/env python3
"""ローカル専用。ボットまたは対戦の2人と SFU の代役の間で UDP 遅延と損失を再現する。"""

import argparse
import asyncio
import json
import random
import re
from pathlib import Path

from websockets.asyncio.client import connect
from websockets.asyncio.server import serve

HOST = "127.0.0.1"
DUEL_PORT = 8790
DUEL_PATH = re.compile(r"/room/[a-zA-Z0-9_-]{1,64}/ws\?map=duel&tick_hz=60&timer=timeout")


def redirect(message, kind, port):
    """両端が自分で生成した IPv4 ループバックの単一候補だけを扱う。"""
    packet = json.loads(message)
    if packet["kind"] != kind or (kind == "offer" and packet.get("local") is not True):
        raise ValueError("ローカル SFU を使用してください")
    address = None
    components = set()
    lines = packet["sdp"].splitlines(keepends=True)
    for i, line in enumerate(lines):
        if not line.startswith("a=candidate:"):
            continue
        fields = line.split()
        if (
            len(fields) < 8
            or fields[1] not in {'1', '2'}
            or fields[1] in components
            or (address and int(fields[5]) != address[1])
            or fields[2].lower() != "udp"
            or fields[4] != HOST
            or fields[6:8] != ["typ", "host"]
            or not 1024 <= int(fields[5]) < 65536
        ):
            raise ValueError("ローカル UDP 候補が不正です")
        components.add(fields[1])
        address = (HOST, int(fields[5]))
        fields[5] = str(port)
        lines[i] = " ".join(fields) + "\r\n"
    if '1' not in components:
        raise ValueError("ローカル UDP 候補がありません")
    packet["sdp"] = "".join(lines)
    return json.dumps(packet), address


class Circuit(asyncio.DatagramProtocol):
    def __init__(self, loss, seed, delay_ms=0):
        self.rng = [random.Random(seed * 2 + i) for i in range(2)]
        self.endpoints = [None, None]
        self.loss = loss
        self.active = False
        self.counts = [{"received": 0, "dropped": 0} for _ in range(2)]
        self.errors = 0
        self.delay = delay_ms / 1000
        self.pending = {}
        self.in_flight = 0
        self.bytes = [0, 0]

    def connection_made(self, transport):
        self.transport = transport

    def error_received(self, exc):
        self.errors += 1

    def datagram_received(self, data, addr):
        if addr not in self.endpoints:
            return
        direction = self.endpoints.index(addr)
        target = self.endpoints[1 - direction]
        if not target:
            return
        if self.active:
            counter = self.counts[direction]
            counter["received"] += 1
            self.bytes[direction] += len(data)
            if self.rng[direction].randrange(100) < self.loss:
                counter["dropped"] += 1
                return
            if self.delay:
                if len(self.pending) >= 1024:
                    self.errors += 1
                    return

                # コールバックでタイマー自身を参照すると、送信後も循環参照が残る。
                key = object()
                self.pending[key] = asyncio.get_running_loop().call_later(
                    self.delay, self._deliver, key, data, target
                )
                return
        self.transport.sendto(data, target)

    def _deliver(self, key, data, target):
        del self.pending[key]
        self.transport.sendto(data, target)

    def close(self):
        # 測定打ち切り時に回線上に残る分は、確率的に破棄した分と区別する。
        self.in_flight = len(self.pending)
        for handle in self.pending.values():
            handle.cancel()
        self.pending.clear()
        self.transport.close()


async def upstream(client, relay, circuit):
    # 制御用 WebSocket は間引かない。両端が接続した後に損失を有効化する。
    async for frame in client:
        if not circuit.active and isinstance(frame, str):
            if json.loads(frame)["kind"] == "ready":
                circuit.active = True
        await relay.send(frame)


async def downstream(relay, client):
    async for frame in relay:
        await client.send(frame)


def benchmark_path(args, room):
    return (
        f"/room/{room}/ws?tick_hz={args.tick_hz}&timer={args.timer}"
        "&rays=0&rewind=0"
    )


async def run_bot(args, port, room):
    with (args.out / "bot.log").open("xb") as log:
        bot = await asyncio.create_subprocess_exec(
            args.bot, "--transport", "realtime", "--url", f"ws://{HOST}:{port}",
            "--players", str(args.players), "--duration-secs", str(args.duration),
            "--tick-hz", str(args.tick_hz), "--timer", args.timer,
            "--room", room, "--out", str(args.out / "bot.csv"),
            stdout=log, stderr=asyncio.subprocess.STDOUT,
        )
        try:
            return await asyncio.wait_for(bot.wait(), args.duration + 55)
        finally:
            if bot.returncode is None:
                bot.kill()
                await bot.wait()


async def measure(args):
    out = args.out
    out.mkdir(parents=True, exist_ok=False)
    room = f"loss-{args.loss}-{args.seed}"
    path = None if args.duel else benchmark_path(args, room)
    circuits = []
    failures = []
    finished = asyncio.Event()
    closed = 0

    async def accept(client):
        nonlocal path, closed
        requested = client.request.path
        if (
            "Origin" in client.request.headers
            or len(circuits) >= args.players
            or (path is None and not DUEL_PATH.fullmatch(requested))
            or (path is not None and path != requested)
        ):
            await client.close(1008)
            return
        # 対戦は最初に入った1室だけを試す。接続先を参加者に指定させない。
        path = requested
        circuit = Circuit(args.loss, args.seed * 16 + len(circuits), args.delay_ms)
        circuits.append(circuit)
        transport, _ = await asyncio.get_running_loop().create_datagram_endpoint(
            lambda: circuit, local_addr=(HOST, 0)
        )
        try:
            async with connect(
                f"ws://{HOST}:{args.relay_port}{path}",
                proxy=None, compression=None, ping_interval=None,
            ) as relay:
                async with asyncio.timeout(30):
                    port = transport.get_extra_info("sockname")[1]
                    offer, circuit.endpoints[1] = redirect(await relay.recv(), "offer", port)
                    await client.send(offer)
                    answer, circuit.endpoints[0] = redirect(await client.recv(), "answer", port)
                    await relay.send(answer)
                tasks = [
                    asyncio.create_task(upstream(client, relay, circuit)),
                    asyncio.create_task(downstream(relay, client)),
                ]
                try:
                    await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
                finally:
                    for task in tasks:
                        task.cancel()
                    for result in await asyncio.gather(*tasks, return_exceptions=True):
                        if isinstance(result, Exception):
                            raise result
        except Exception as exc:
            failures.append(str(exc))
        finally:
            circuit.close()
            closed += 1
            if closed == args.players:
                finished.set()

    async with serve(
        accept, HOST, DUEL_PORT if args.duel else 0, compression=None, ping_interval=None, max_size=65536,
    ) as server:
        port = server.sockets[0].getsockname()[1]
        if args.duel:
            print(f"通信対戦の2人を待機中 {HOST}:{port}", flush=True)
            try:
                await asyncio.wait_for(finished.wait(), args.duration)
                status = 0
            except TimeoutError:
                failures.append("対戦の試験時間を超過しました")
                status = 1
        else:
            status = await run_bot(args, port, room)

    valid = (
        status == 0
        and not failures
        and len(circuits) == args.players
        and all(c.active and not c.errors and all(n["received"] for n in c.counts) for c in circuits)
    )
    result = dict(
        valid=valid, seed=args.seed, loss=args.loss, players=args.players, duration=args.duration,
        delay_ms=args.delay_ms, mode="duel" if args.duel else "benchmark",
        tick_hz=args.tick_hz, timer=args.timer,
        udp=[
            dict(up=c.counts[0], down=c.counts[1], errors=c.errors, in_flight=c.in_flight,
                 up_bytes=c.bytes[0], down_bytes=c.bytes[1])
            for c in circuits
        ],
        failures=failures,
    )
    (out / "udp.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    if not args.duel:
        print((out / "bot.log").read_text(encoding="utf-8"))
    if not valid:
        raise SystemExit(f"試験が成立しませんでした。{out / 'udp.json'} を確認してください")
    for name, index in [("上り", 0), ("下り", 1)]:
        total = sum(c.counts[index]["received"] for c in circuits)
        lost = sum(c.counts[index]["dropped"] for c in circuits)
        print(f"{name} UDP 損失 {lost} / {total} ({lost / total:.3%})")


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--bot", default="target/release/edge-bot")
    mode.add_argument("--duel", action="store_true", help="8790で1試合だけ対戦を待ち受ける")
    parser.add_argument("--relay-port", type=int, help="中継のポート（通常8790、対戦時8791）")
    parser.add_argument("--loss", type=int, choices=[0, 1, 3, 5], required=True)
    parser.add_argument("--delay-ms", type=int, default=0, help="片道の追加遅延（0〜500 ms）")
    parser.add_argument("--seed", type=int, default=701)
    parser.add_argument("--players", type=int, choices=range(1, 17))
    parser.add_argument("--duration", type=int, help="計測秒数（既定60秒、対戦時は待機を含む上限180秒）")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--tick-hz", type=int, choices=(30, 60), help="配信周期（通常30、対戦時は60固定）")
    parser.add_argument("--timer", choices=("interval", "timeout"), help="通常は interval、対戦時は timeout 固定")
    options = parser.parse_args(argv)
    if options.tick_hz is None:
        options.tick_hz = 60 if options.duel else 30
    if options.timer is None:
        options.timer = "timeout" if options.duel else "interval"
    if options.duel and (options.tick_hz != 60 or options.timer != "timeout"):
        parser.error("通信対戦は60 Hz の timeout を使ってください")
    if options.players is None:
        options.players = 2 if options.duel else 8
    if options.duration is None:
        options.duration = 180 if options.duel else 60
    if options.relay_port is None:
        options.relay_port = 8791 if options.duel else 8790
    if options.duel and (options.players != 2 or options.relay_port == DUEL_PORT):
        parser.error("対戦の人数は2人、中継には8790以外のポートを指定してください")
    if not 0 <= options.delay_ms <= 500:
        parser.error("片道の遅延は0〜500 ms で指定してください")
    if options.seed < 0 or options.duration < 2 or not 1024 <= options.relay_port <= 65535:
        parser.error("seed、duration、relay-port を確認してください")
    return options


if __name__ == "__main__":
    asyncio.run(measure(parse_args()))
