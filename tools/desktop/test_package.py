"""配布物に必要な素材が揃い、検査に失敗しても以前の ZIP が残ることを確かめる。"""
from pathlib import Path
import re
import shutil
import tempfile
import unittest
from unittest import mock
import zipfile

from package import ASSETS, ROOT, package


class PackageTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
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

    def test_failed_smoke_test_keeps_previous_archive(self):
        self.archive.write_bytes(b"previous")
        with mock.patch("package.smoke_test", side_effect=ValueError("起動に失敗")):
            with self.assertRaisesRegex(ValueError, "起動に失敗"):
                package(self.binary, self.archive, root=self.root, smoke=True)
        self.assertEqual(self.archive.read_bytes(), b"previous")


if __name__ == "__main__":
    unittest.main()
