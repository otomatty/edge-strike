"""ローカル対戦用の ZIP はサーバーの必須ファイルだけを同梱する。"""
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock
import zipfile

from package_host import FOLDER, WORKER, package


class HostPackageTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.ext = ".exe" if os.name == "nt" else ""
        self.runtime = self.root / f"workerd{self.ext}"
        self.host = self.root / f"edge-host{self.ext}"
        self.relay = self.root / f"edge-relay{self.ext}"
        self.archive = self.root / "host.zip"
        for path in (self.runtime, self.host, self.relay):
            path.write_bytes(b"test")
            path.chmod(0o700)
        for name in [*WORKER, "tools/desktop/LICENSE-workerd.txt", "tools/desktop/local-match.md",
                     "server-do/.env", "server-do/build/.dev.vars", "edge-client"]:
            path = self.root / name
            path.parent.mkdir(exist_ok=True, parents=True)
            path.write_bytes(b"file")

    def build(self):
        package(self.root, self.runtime, self.archive, root=self.root)

    def test_extracted_host_and_allowed_files_only(self):
        def check(actual):
            self.assertNotEqual(actual, self.host)
            self.assertEqual(actual.read_bytes(), self.host.read_bytes())
            for name in WORKER:
                self.assertTrue((actual.parent / name).is_file())
        with mock.patch("package_host.check", side_effect=check) as verify:
            self.build()
        verify.assert_called_once()
        with zipfile.ZipFile(self.archive) as bundle:
            self.assertIsNone(bundle.testzip())
            self.assertCountEqual(bundle.namelist(), [
                f"{FOLDER}/{name}" for name in [
                    self.host.name, self.relay.name, self.runtime.name,
                    "README.md", "LICENSE-workerd.txt", *WORKER,
                ]
            ])

    def test_incomplete_worker_or_failed_check_keeps_previous_zip(self):
        self.archive.write_bytes(b"previous")
        with mock.patch("package_host.check", side_effect=RuntimeError("対戦開始に失敗")):
            with self.assertRaisesRegex(RuntimeError, "対戦開始に失敗"):
                self.build()
        self.assertEqual(self.archive.read_bytes(), b"previous")
        (self.root / "server-do/build/index_bg.wasm").unlink()
        with self.assertRaises(FileNotFoundError):
            self.build()
        self.assertEqual(self.archive.read_bytes(), b"previous")

    def test_does_not_overwrite_binaries(self):
        for path in [self.runtime, self.host, self.relay]:
            self.archive = path
            with self.assertRaises(ValueError):
                self.build()
            self.assertEqual(path.read_bytes(), b"test")


if __name__ == "__main__":
    unittest.main()
