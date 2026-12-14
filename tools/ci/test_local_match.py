"""ローカルの試合サーバーを使い、失敗時の後片付けを検証する。"""
import os
from pathlib import Path
import socket
import subprocess
import sys
import unittest

RUN = [sys.executable, Path(__file__).with_name("local_match.py")]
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
