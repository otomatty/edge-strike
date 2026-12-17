"""配布物に必要な素材が揃い、検査に失敗しても以前の ZIP が残ることを確かめる。"""
from contextlib import redirect_stdout
import io
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock
import zipfile

from check_window import check_window, inspect_title
from package import ASSETS, ROOT, package


class WindowTests(unittest.TestCase):
    def test_refuses_to_send_keys_on_an_unrelated_display(self):
        with mock.patch.dict("os.environ", {"XAUTHORITY": "elsewhere"}), \
                mock.patch("check_window.subprocess.Popen") as launch:
            with self.assertRaisesRegex(RuntimeError, "--window-test"):
                check_window("edge-client")
        launch.assert_not_called()

    def test_detects_game_exit_before_waiting_for_a_window(self):
        game = mock.Mock(pid=24, returncode=101)
        game.poll.return_value = 101
        with mock.patch("check_window.subprocess.run") as run:
            with self.assertRaisesRegex(RuntimeError, "101"):
                inspect_title(game)
        run.assert_not_called()

    def test_does_not_send_keys_when_title_stays_blank(self):
        game = mock.Mock(pid=24)
        game.poll.return_value = None
        with mock.patch("check_window.game_window", return_value="12"), \
                mock.patch("check_window.subprocess.check_output", return_value=bytes(96 * 54 * 3)), \
                mock.patch("check_window.subprocess.run") as run, \
                mock.patch("check_window.time.monotonic", side_effect=[0, 1, 52]), \
                mock.patch("check_window.time.sleep"):
            with self.assertRaisesRegex(TimeoutError, "タイトル"):
                inspect_title(game)
        run.assert_called_once_with(["xdotool", "windowfocus", "--sync", "12"],
                                    check=True, timeout=5)
        game.wait.assert_not_called()


class PackageTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        # Windows の一時ディレクトリは短縮名を含む場合がある。展開前に絶対パスを揃える。
        self.root = Path(tmp.name).resolve()
        self.archive = self.root / "game.zip"
        self.binary = self.root / "edge-client"
        self.binary.write_bytes(b"client")
        self.binary.chmod(0o700)
        for name in ["client/README.md", *(f"assets/{asset}" for asset in ASSETS)]:
            destination = self.root / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, destination)

    def test_covers_client_asset_references(self):
        referenced = set()
        for source in (ROOT / "client/src").rglob("*.rs"):
            referenced.update(re.findall(
                r'"((?:desktop|audio|props|weapons|textures)/[^"]+\.(?:ogg|png|glb|ktx2))"',
                source.read_text(encoding="utf-8"),
            ))
        for name in list(referenced):
            if name.startswith("props/") and name.endswith("_lod0.glb"):
                referenced.update(name.replace("lod0", f"lod{i}") for i in (1, 2))
        self.assertEqual(referenced, set(ASSETS))

    def test_only_runtime_files_in_windows_and_linux_archives(self):
        (self.root / "assets/desktop/private.ogg").write_bytes(b"test")
        (self.root / "edge-strike.local.ron").write_bytes(b"test")
        for name in ("edge-client", "edge-client.exe"):
            with self.subTest(name):
                program = self.binary.rename(self.root / name) if name != self.binary.name else self.binary
                package(program, self.archive, root=self.root)
                with zipfile.ZipFile(self.archive) as bundle:
                    self.assertIsNone(bundle.testzip())
                    self.assertCountEqual(bundle.namelist(), [
                        f"edge-strike/{name}", "edge-strike/README.md",
                        *(f"edge-strike/assets/{asset}" for asset in ASSETS),
                    ])

    def test_missing_or_damaged_assets_leave_previous_archive_intact(self):
        self.archive.write_bytes(b"previous")
        for asset, data in (
            ("desktop/play.ogg", None),
            ("desktop/port.png", b""),
            ("textures/harbor/sky.ktx2", b"not a cubemap"),
            ("textures/harbor/quay_normal.ktx2", (ROOT / "assets/textures/harbor/quay_normal.ktx2").read_bytes()[:104]),
            ("props/crate_wood_lod1.glb", b"glTFbroken"),
            ("audio/voice/ann_match_start.ogg", b"version https://git-lfs.github.com"),
        ):
            with self.subTest(asset):
                path = self.root / "assets" / asset
                if data is None:
                    path.unlink()
                else:
                    path.write_bytes(data)
                with self.assertRaises((FileNotFoundError, ValueError)):
                    package(self.binary, self.archive, root=self.root)
                self.assertEqual(self.archive.read_bytes(), b"previous")
                shutil.copyfile(ROOT / "assets" / asset, path)

    def test_window_test_rejects_another_platform(self):
        windows = self.binary.rename(self.root / "edge-client.exe")
        with mock.patch("package.sys.platform", "linux"), self.assertRaisesRegex(ValueError, "OS"):
            package(windows, self.archive, root=self.root, window=True)
        self.assertFalse(self.archive.exists())

    def test_windows_test_uses_only_the_extracted_executable(self):
        windows = self.binary.rename(self.root / "edge-client.exe")
        with mock.patch("package.sys.platform", "win32"), mock.patch("package.subprocess.run") as run:
            run.return_value = subprocess.CompletedProcess([], 0, stdout=b"--assets --preset")
            package(windows, self.archive, root=self.root, window=True)
        help_call, window_call = run.call_args_list
        temporary = Path(window_call.kwargs["cwd"])
        program = str(temporary / "edge-strike" / "edge-client.exe")
        self.assertEqual(help_call.args[0], [program, "--help"])
        command = window_call.args[0]
        self.assertEqual(command[0], "pwsh")
        self.assertEqual(Path(command[-3]), ROOT / "tools/desktop/check_windows.ps1")
        self.assertEqual(command[-2:], ["-Program", program])
        self.assertGreater(window_call.kwargs["timeout"], 90 + 45)
        self.assertTrue(window_call.kwargs["check"])
        self.assertFalse(temporary.exists())
        self.assertTrue(self.archive.is_file())

    @unittest.skipUnless(sys.platform.startswith("linux"), "Linux 版のみ")
    def test_window_test_runs_extracted_binary_and_keeps_previous_zip_on_error(self):
        self.archive.write_bytes(b"previous")
        # 意図的な検査失敗を Actions 自体のエラーとして報告しない。
        with (
            mock.patch("package.subprocess.run") as run,
            mock.patch.dict("os.environ", {"GITHUB_ACTIONS": "true"}),
            redirect_stdout(io.StringIO()) as output,
        ):
            run.side_effect = [
                subprocess.CompletedProcess([], 0, stdout=b"--assets --preset"),
                subprocess.CalledProcessError(1, "xvfb-run", output=b"startup 50%\r\nfailed"),
            ]
            with self.assertRaises(subprocess.CalledProcessError):
                package(self.binary, self.archive, root=self.root, window=True)
        self.assertEqual(output.getvalue().splitlines(), [
            "::error::Linux 版の画面検査に失敗しました。startup 50%25%0D%0Afailed",
        ])
        help_call, window_call = run.call_args_list
        temporary = Path(window_call.kwargs["cwd"])
        program = str(temporary / "edge-strike" / "edge-client")
        self.assertEqual(help_call.args[0], [program, "--help"])
        self.assertEqual(window_call.args[0][0], "xvfb-run")
        self.assertEqual(window_call.args[0][-1], program)
        self.assertTrue(window_call.kwargs["check"])
        self.assertFalse(temporary.exists())
        self.assertEqual(self.archive.read_bytes(), b"previous")

    def test_failed_smoke_test_keeps_previous_archive(self):
        self.archive.write_bytes(b"previous")
        with mock.patch("package.smoke_test", side_effect=ValueError("起動に失敗")):
            with self.assertRaisesRegex(ValueError, "起動に失敗"):
                package(self.binary, self.archive, root=self.root, smoke=True)
        self.assertEqual(self.archive.read_bytes(), b"previous")


if __name__ == "__main__":
    unittest.main()
