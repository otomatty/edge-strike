"""隔離した TCP 回線で edge-bot を実行する。接続先はローカル開発サーバーに固定。"""
import argparse
import asyncio
import csv
from datetime import datetime, timezone
from pathlib import Path
import tempfile

from guest import PLAYERS, build, connection_pairs
from report import THRESHOLD_MS, analyze

# 時間帯の影響が一つの損失率に偏らないように順番を変える。
TRIALS = [(701, (0, 1, 3, 5)), (702, (5, 3, 1, 0)), (703, (1, 5, 0, 3))]


async def copy(reader, writer):
    while data := await reader.read(65536):
        writer.write(data)
        await writer.drain()


async def relay(client, left, right):
    upstream = None
    tasks = []
    try:
        upstream = await asyncio.open_connection("127.0.0.1", 8787)
        # ボット → 左ポート → ゲスト内 TCP → 右ポート → 開発サーバー。逆向きも同様。
        for a, b in ((client, left), (right, upstream)):
            tasks.append(asyncio.create_task(copy(a[0], b[1])))
            tasks.append(asyncio.create_task(copy(b[0], a[1])))
        done, _ = await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
        for task in done:
            task.result()
    finally:
        for task in tasks:
            task.cancel()
        await asyncio.gather(*tasks, return_exceptions=True)
        client[1].close()
        if upstream is not None:
            upstream[1].close()


async def run_bot(bot, channels, name, prefix, seconds):
    connections = []

    def accept(reader, writer):
        if len(connections) == len(channels):
            writer.close()
            return
        pair = channels[len(connections)]
        connections.append(asyncio.create_task(relay((reader, writer), *pair)))

    server = await asyncio.start_server(accept, "127.0.0.1", 0)
    port = server.sockets[0].getsockname()[1]
    try:
        async with server:
            with prefix.with_suffix(".log").open("wb") as log:
                proc = await asyncio.create_subprocess_exec(
                    bot, "--url", f"ws://127.0.0.1:{port}", "--room", name,
                    "--players", str(PLAYERS), "--duration-secs", str(seconds),
                    "--tick-hz", "30", "--input-hz", "60", "--ping-hz", "2",
                    "--warmup-secs", "0", "--stall-ms", str(THRESHOLD_MS),
                    "--out", prefix.with_suffix(".csv"), stdout=log, stderr=log,
                )
                try:
                    status = await asyncio.wait_for(proc.wait(), seconds + 35)
                finally:
                    if proc.returncode is None:
                        proc.kill()
                        await proc.wait()
    finally:
        for task in connections:
            task.cancel()
        results = await asyncio.gather(*connections, return_exceptions=True)
    for result in results:
        if isinstance(result, Exception):
            raise result
    if status or len(connections) != PLAYERS:
        raise RuntimeError(f"計測を完了できません。{prefix}.log を確認してください")


async def run(args):
    trials = TRIALS if args.loss is None else [(args.seed, (args.loss,))]
    output = args.out
    output.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory() as temp, (output / "summary.csv").open(
        "w", encoding="utf-8", newline=""
    ) as summary:
        image = build(Path(temp), args.modules)
        writer = None
        for seed, losses in trials:
            for loss in losses:
                name = f"loss-{seed}-{loss}"
                prefix = output / name
                print(f"{name} を開始", flush=True)
                with prefix.with_suffix(".vm").open("w", encoding="utf-8") as log:
                    async with connection_pairs(args.kernel, image, loss, seed, log) as pairs:
                        await run_bot(args.bot.resolve(), pairs, name, prefix, args.seconds)
                row = analyze(prefix, loss, seed, args.seconds)
                if writer is None:
                    writer = csv.DictWriter(summary, fieldnames=row.keys())
                    writer.writeheader()
                writer.writerow(row)
                summary.flush()
                print(f"{name} 最長 {row['max_ms']} ms、200 ms 超 {row['stalls']} 回", flush=True)
    print(output / "summary.csv")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    parser.add_argument("--kernel", type=Path, required=True, help="ゲストの vmlinuz")
    parser.add_argument("--modules", type=Path, required=True, help="ゲストの lib/modules/<バージョン>")
    parser.add_argument("--bot", type=Path, default=Path("target/release/edge-bot"))
    parser.add_argument("--out", type=Path, default=Path("out") / f"loss-{stamp}")
    parser.add_argument("--seconds", type=int, default=60)
    parser.add_argument("--loss", type=int, choices=[0, 1, 3, 5], help="指定すると1回だけ計測する")
    parser.add_argument("--seed", type=int, default=701, help="1回だけ計測するときのシード")
    args = parser.parse_args()
    if args.seconds < 1 or not 0 < args.seed < 2**32:
        parser.error("秒数とシードには正の整数を指定してください（シードは32ビット以内）")
    if not args.modules.is_dir():
        parser.error(f"モジュールディレクトリが見つかりません {args.modules}")
    for path in (args.kernel, args.bot):
        if not path.is_file():
            parser.error(f"ファイルが見つかりません {path}")
    asyncio.run(run(args))
