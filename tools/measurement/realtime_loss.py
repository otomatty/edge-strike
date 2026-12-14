#!/usr/bin/env python3
"""ローカル専用。計測ボットと SFU の代役の間で UDP データグラムを間引く。"""

import argparse
import asyncio
import json
import random
from pathlib import Path

from websockets.asyncio.client import connect
from websockets.asyncio.server import serve

HOST = "127.0.0.1"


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
    def __init__(self, loss, seed):
        self.rng = [random.Random(seed * 2 + i) for i in range(2)]
        self.endpoints = [None, None]
        self.loss = loss
        self.active = False
        self.counts = [{"received": 0, "dropped": 0} for _ in range(2)]
        self.errors = 0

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
            if self.rng[direction].randrange(100) < self.loss:
                counter["dropped"] += 1
                return
        self.transport.sendto(data, target)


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


async def measure(args):
    out = args.out
    out.mkdir(parents=True, exist_ok=False)
    room = f"loss-{args.loss}-{args.seed}"
    path = f"/room/{room}/ws?tick_hz=30&timer=interval&rays=0&rewind=0"
    circuits = []
    failures = []

    async def accept(client):
        if (
            client.request.path != path
            or "Origin" in client.request.headers
            or len(circuits) >= args.players
        ):
            await client.close(1008)
            return
        circuit = Circuit(args.loss, args.seed * 16 + len(circuits))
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
            transport.close()

    async with serve(
        accept, HOST, 0, compression=None, ping_interval=None, max_size=65536,
    ) as server:
        port = server.sockets[0].getsockname()[1]
        with (out / "bot.log").open("xb") as log:
            bot = await asyncio.create_subprocess_exec(
                args.bot, "--transport", "realtime", "--url", f"ws://{HOST}:{port}",
                "--players", str(args.players), "--duration-secs", str(args.duration),
                "--room", room, "--out", str(out / "bot.csv"),
                stdout=log, stderr=asyncio.subprocess.STDOUT,
            )
            try:
                status = await asyncio.wait_for(bot.wait(), args.duration + 55)
            finally:
                if bot.returncode is None:
                    bot.kill()
                    await bot.wait()

    valid = (
        status == 0
        and not failures
        and len(circuits) == args.players
        and all(c.active and not c.errors and all(n["received"] for n in c.counts) for c in circuits)
    )
    result = dict(
        valid=valid, seed=args.seed, loss=args.loss, players=args.players, duration=args.duration,
        udp=[dict(up=c.counts[0], down=c.counts[1], errors=c.errors) for c in circuits],
        failures=failures,
    )
    (out / "udp.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print((out / "bot.log").read_text(encoding="utf-8"))
    if not valid:
        raise SystemExit(f"試験が成立しませんでした。{out / 'udp.json'} を確認してください")
    for name, index in [("上り", 0), ("下り", 1)]:
        total = sum(c.counts[index]["received"] for c in circuits)
        lost = sum(c.counts[index]["dropped"] for c in circuits)
        print(f"{name} UDP 損失 {lost} / {total} ({lost / total:.3%})")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bot", default="target/release/edge-bot")
    parser.add_argument("--relay-port", type=int, default=8790)
    parser.add_argument("--loss", type=int, choices=[0, 1, 3, 5], required=True)
    parser.add_argument("--seed", type=int, default=701)
    parser.add_argument("--players", type=int, choices=range(1, 17), default=8)
    parser.add_argument("--duration", type=int, default=60)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    if options.seed < 0 or options.duration < 2 or not 1024 <= options.relay_port <= 65535:
        parser.error("seed、duration、relay-port を確認してください")
    asyncio.run(measure(options))
