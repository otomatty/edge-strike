"""Linux 上でローカルの試合サーバーと中継を起動し、指定した試験の後で終了する。"""
import argparse
from contextlib import contextmanager
import http.client
import json
import os
from pathlib import Path
import selectors
import signal
import subprocess
import sys
import time

HOST = "127.0.0.1"
CONFIG = Path(__file__).resolve().with_name("match.capnp")


def listen_notice(child, stopped):
    # 改行前に停止した場合も期限を延長しない。
    deadline = time.monotonic() + 15
    line = bytearray()
    with selectors.DefaultSelector() as selector:
        selector.register(child.stdout, selectors.EVENT_READ)
        while b"\n" not in line:
            if stopped:
                raise SystemExit(128 + stopped[0])
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError(f"{child.args[0]} の起動がタイムアウトしました")
            # シグナル後に select が再開されても起動期限まで待ち続けない。
            if not selector.select(min(remaining, 0.2)):
                continue
            chunk = os.read(child.stdout.fileno(), 4096)
            if not chunk or len(line) + len(chunk) > 4096:
                raise RuntimeError(f"{child.args[0]} の待受通知を取得できませんでした")
            line.extend(chunk)
    return line.splitlines()[0].decode()


@contextmanager
def service(stopped, *args):
    if stopped:
        raise SystemExit(128 + stopped[0])
    with subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as child:
        try:
            # 既存のポートへの接続成功ではなく、起動したプロセス自身の待受通知を使う。
            line = listen_notice(child, stopped)
            if not line or child.poll() is not None:
                raise RuntimeError(f"{args[0]} を起動できませんでした")
            yield child, line
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    child.kill()


def run(workerd, relay, port, command, stopped):
    with service(stopped, workerd, "serve", "--control-fd=1", CONFIG) as (server, line):
        info = json.loads(line)
        if info.get("event") != "listen" or info.get("socket") != "http":
            raise RuntimeError(f"workerd の待受通知が不正です {line}")
        connection = http.client.HTTPConnection(HOST, info["port"], timeout=5)
        try:
            connection.request("GET", "/health")
            response = connection.getresponse()
            if response.status != 200 or response.read() != b"ok":
                raise RuntimeError("試合サーバーの /health に失敗しました")
        finally:
            connection.close()

        upstream = f"ws://{HOST}:{info['port']}"
        with service(stopped, relay, "--upstream", upstream, "--port", str(port)) as (link, ready):
            if not ready.endswith(f" ws://{HOST}:{port}"):
                raise RuntimeError(f"中継の待受通知が不正です {ready}")
            if stopped:
                return 128 + stopped[0]
            with subprocess.Popen(command, start_new_session=True) as test:
                try:
                    print(ready, flush=True)
                    while not stopped:
                        try:
                            result = test.wait(timeout=1)
                        except subprocess.TimeoutExpired:
                            result = None
                        if stopped:
                            return 128 + stopped[0]
                        if server.poll() is not None or link.poll() is not None:
                            raise RuntimeError("試験中に試合サーバーか中継が停止しました")
                        if result is not None:
                            return result
                    return 128 + stopped[0]
                finally:
                    # 親コマンドが先に終了しても、この試験が起動した子孫を残さない。
                    try:
                        os.killpg(test.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--workerd", default="workerd")
    target = Path(os.environ.get("CARGO_TARGET_DIR") or "target")
    parser.add_argument("--relay", type=Path, default=target / "debug/edge-relay")
    parser.add_argument("--port", type=int, default=8790)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command or not 1 <= args.port <= 65535:
        parser.error("1〜65535のポートと、実行するコマンドを指定してください")
    # 起動と子プロセスの登録の間に割り込んでも、後片付けを必ず実行する。
    stopped = []
    for sig in (signal.SIGTERM, signal.SIGINT):
        signal.signal(sig, lambda number, _: stopped.append(number))
    return run(args.workerd, args.relay.resolve(), args.port, command, stopped)


if __name__ == "__main__":
    sys.exit(main())
