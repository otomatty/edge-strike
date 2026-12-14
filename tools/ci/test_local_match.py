"""ローカルの試合サーバーを使い、失敗時の後片付けを検証する。"""
import os
from pathlib import Path
import select
import socket
import subprocess
import sys
import tempfile
import unittest

RUN = [sys.executable, Path(__file__).resolve().with_name("local_match.py")]
HOST = "127.0.0.1"


def free_port():
    with socket.socket() as sock:
        sock.bind((HOST, 0))
        return sock.getsockname()[1]


class LocalMatchTest(unittest.TestCase):
    def test_busy_port_does_not_start_command_or_stop_other_service(self):
        with socket.socket() as existing:
            existing.bind((HOST, 0))
            existing.listen(1)
            result = subprocess.run(
                [*RUN, "--port", str(existing.getsockname()[1]), "--", sys.executable,
                 "-c", "print('STARTED')"], capture_output=True, timeout=25,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertNotIn(b"STARTED", result.stdout)
            with socket.create_connection(existing.getsockname(), timeout=1):
                pass

    def test_failure_is_propagated_and_port_released(self):
        port = free_port()
        result = subprocess.run(
            [*RUN, "--port", str(port), "--", sys.executable, "-c", "raise SystemExit(37)"],
            timeout=25,
        )
        self.assertEqual(result.returncode, 37)
        with socket.socket() as sock:
            sock.bind((HOST, port))

    def test_uses_shared_cargo_target_outside_the_repository(self):
        target = Path(os.environ.get("CARGO_TARGET_DIR") or "target").resolve()
        with tempfile.TemporaryDirectory() as empty:
            result = subprocess.run(
                [*RUN, "--port", str(free_port()), "--", sys.executable, "-c", "pass"],
                cwd=empty, env={**os.environ, "CARGO_TARGET_DIR": str(target)},
                capture_output=True, timeout=25,
            )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_cancel_while_waiting_for_notice(self):
        with tempfile.TemporaryDirectory() as directory:
            silent = Path(directory, "silent")
            silent.write_text(
                f"#!{sys.executable}\nimport os, sys, time\n"
                "print(os.getpid(), file=sys.stderr, flush=True)\ntime.sleep(30)\n",
                encoding="utf-8",
            )
            silent.chmod(0o700)
            with subprocess.Popen(
                [*RUN, "--workerd", silent, "--", sys.executable, "-c", "raise SystemExit(37)"],
                stderr=subprocess.PIPE,
            ) as runner:
                try:
                    self.assertTrue(select.select([runner.stderr], [], [], 5)[0])
                    pid = int(runner.stderr.readline())
                    runner.terminate()
                    self.assertEqual(runner.wait(timeout=5), 143)
                    with self.assertRaises(ProcessLookupError):
                        os.kill(pid, 0)
                finally:
                    if runner.poll() is None:
                        runner.terminate()

    def test_exited_command_leaves_no_child_holding_output_open(self):
        # 子孫もパイプを保持するので、親だけを待つ実装ではタイムアウトする。
        result = subprocess.run(
            [*RUN, "--port", str(free_port()), "--", sys.executable, "-c",
             "import subprocess, sys; "
             "subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)']); "
             "raise SystemExit(37)"],
            capture_output=True, timeout=25,
        )
        self.assertEqual(result.returncode, 37, result.stderr)

    def test_cancel_reaps_test_process(self):
        port = free_port()
        with subprocess.Popen(
            [*RUN, "--port", str(port), "--", sys.executable, "-c",
             "import os, time; print(os.getpid(), flush=True); time.sleep(30)"],
            stdout=subprocess.PIPE, text=True,
        ) as runner:
            # 起動通知とテスト側の出力はどちらが先に届いてもよい。
            lines = [runner.stdout.readline().strip() for _ in range(2)]
            runner.terminate()
            self.assertEqual(runner.wait(timeout=15), 143)
            pid, = [int(line) for line in lines if line.isdecimal()]
            with self.assertRaises(ProcessLookupError):
                os.kill(pid, 0)
        with socket.socket() as sock:
            sock.bind((HOST, port))


if __name__ == "__main__":
    unittest.main()
