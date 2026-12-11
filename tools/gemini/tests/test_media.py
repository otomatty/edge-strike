"""変換とギャラリーの出力を一時ディレクトリで検証する。"""

from io import BytesIO
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import MagicMock, Mock, patch
import wave

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import build_gallery
import common
import generate_images
import generate_music
import generate_speech


def sample_wav():
    data = BytesIO()
    with wave.open(data, "wb") as wav:
        wav.setparams((1, 2, 24000, 0, "NONE", ""))
        wav.writeframes(b"\x00\x40\x00\xc0" * 12000)
    return data.getvalue()


class MediaTest(unittest.TestCase):
    def test_image_png_passthrough_and_webp_conversion(self):
        image = MagicMock()
        image.size = (1024, 512)
        image.width, image.height = image.size
        api = SimpleNamespace(open=MagicMock(), Resampling=SimpleNamespace(LANCZOS=object()))
        api.open.return_value.__enter__.return_value = image
        media = common.Media(b"original", "image/png", "")
        with TemporaryDirectory() as directory, patch.dict(sys.modules, {"PIL": SimpleNamespace(Image=api)}):
            png = Path(directory) / "example.png"
            details, extra = generate_images.convert({}, media, png)
            self.assertEqual(png.read_bytes(), media.data)
            self.assertEqual(details, {"width": 1024, "height": 512, "mime_type": "image/png"})
            self.assertIsNone(extra)
            image.save.assert_not_called()

            webp = png.with_suffix(".webp")
            generate_images.convert({"max_long_edge": 512}, media, webp)
            image.thumbnail.assert_called_once_with((512, 512), api.Resampling.LANCZOS)
            image.save.assert_called_once_with(webp, format="WEBP", quality=90, method=6)

    def test_music_trim_preserves_original_and_uses_relative_fade(self):
        media = common.Media(b"api mp3", "audio/mpeg", "")
        item = {"trim": {"start": 2, "duration": 8, "fade_out": 1.5}}
        with TemporaryDirectory() as directory:
            output = Path(directory) / "clip.ogg"

            def execute(args):
                self.assertEqual(Path(args[args.index("-i") + 1]).read_bytes(), media.data)
                self.assertEqual(args[args.index("-ss") + 1], "2.0")
                self.assertEqual(args[args.index("-t") + 1], "8.0")
                self.assertIn("afade=t=out:st=6.5:d=1.5", args)
                self.assertIn("libvorbis", args)
                output.write_bytes(b"ogg")

            with patch.object(generate_music, "run_command", side_effect=execute):
                with patch.object(generate_music, "inspect_audio", return_value={"duration_seconds": 8}) as inspect:
                    details, original = generate_music.convert(item, media, output)
            inspect.assert_called_once_with(output)
            self.assertEqual(details["duration_seconds"], 8)
            self.assertEqual(original.name, "clip.full.mp3")
            self.assertEqual(original.read_bytes(), media.data)

    def test_speech_measures_original_and_inspects_ogg(self):
        media = common.Media(sample_wav(), "audio/wav", "")
        with TemporaryDirectory() as directory:
            output = Path(directory) / "announcement.ogg"

            def execute(args):
                self.assertEqual(Path(args[args.index("-i") + 1]).read_bytes(), media.data)
                self.assertIn("libvorbis", args)
                self.assertEqual(args[args.index("-q:a") + 1], "5")
                output.write_bytes(b"ogg")

            with patch.object(generate_speech, "run_command", side_effect=execute):
                with patch.object(generate_speech, "inspect_audio", return_value={"silent_suspected": True}):
                    details, extra = generate_speech.convert({}, media, output)
        self.assertIsNone(extra)
        self.assertTrue(details["silent_suspected"])
        wav = details["source_wav"]
        self.assertEqual((wav["duration_seconds"], wav["sample_rate"], wav["channels"]), (1, 24000, 1))
        self.assertEqual((wav["peak_amplitude"], wav["rms"]), (16384, 16384))
        self.assertAlmostEqual(wav["max_volume_dbfs"], -6.0206, places=4)

    def test_audio_inspection_and_silent_threshold(self):
        probe = SimpleNamespace(stdout='{"streams":[{"sample_rate":"24000","channels":1}],"format":{"duration":"8.0"}}')
        for dbfs, silent in (("-50.1", True), ("-50.0", False), ("-inf", True)):
            with self.subTest(dbfs=dbfs):
                volume = SimpleNamespace(stderr=f"[Parsed_volumedetect] max_volume: {dbfs} dB")
                with patch.object(common, "run_command", side_effect=[probe, volume]) as command:
                    details = common.inspect_audio(Path("sample.ogg"))
                self.assertEqual(details["duration_seconds"], 8)
                self.assertEqual(details["sample_rate"], 24000)
                self.assertEqual(details["channels"], 1)
                self.assertEqual(details["silent_suspected"], silent)
                self.assertEqual([call.args[0][0] for call in command.call_args_list], ["ffprobe", "ffmpeg"])

    def test_missing_external_command(self):
        with patch.object(subprocess, "run", side_effect=FileNotFoundError):
            with self.assertRaisesRegex(common.ToolError, "ffmpeg が見つかりません"):
                common.run_command(["ffmpeg", "-version"])


class GalleryTest(unittest.TestCase):
    def test_galleries_use_relative_paths_and_recorded_metadata(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            texture = root / "assets/textures/reference/tex_concrete_wall.webp"
            audio = root / "assets/audio/music/menu_theme_draft.mp3"
            for output in (texture, audio):
                output.parent.mkdir(parents=True, exist_ok=True)
                output.write_bytes(b"")
                common.meta_path(output).write_text(common.json_text({
                    "model": "記録モデル", "prompt": "実際に送った文面", "generated_at": "2026-12-10T01:02:03+00:00",
                    "duration_seconds": 30.0,
                }), encoding="utf-8")
            self.assertEqual(build_gallery.main([], root=root), 0)
            images = (root / "assets/concept/README.md").read_text(encoding="utf-8")
            sounds = (root / "assets/audio/README.md").read_text(encoding="utf-8")
            for markdown in (images, sounds):
                self.assertTrue(markdown.startswith(build_gallery.NOTICE))
                self.assertIn("記録モデル", markdown)
                self.assertIn("実際に送った文面", markdown)
                self.assertIn("2026-12-10T01:02:03+00:00", markdown)
                self.assertIn("未生成(status: ready)", markdown)
            self.assertIn("](../textures/reference/tex_concrete_wall.webp)", images)
            self.assertIn("- [ ] 既存作品に似ていないことを確認した", images)
            self.assertIn("](music/menu_theme_draft.mp3)", sounds)
            self.assertIn("30.00 秒", sounds)
            self.assertIn("全隊、展開。交戦を開始せよ。", sounds)

    def test_galleries_show_decisions_adoption_and_notes(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            images = build_gallery.image_gallery(root, root / "assets/concept/README.md")
            self.assertTrue(images.startswith(
                f"{build_gallery.NOTICE}\n\n# 画像素材\n\n## 決定事項\n\n"
                "- 2026-12-10(本人): 世界観は A案(潮汐港湾都市)に決定。B案・C案は不採用の案として残す。\n"
            ))
            self.assertIn("### 【採用】世界観 A案", images)
            self.assertIn("### 【不採用の案】世界観 B案", images)
            self.assertIn("### 【不採用の案】世界観 C案", images)
            self.assertIn("### マップ 1", images)
            self.assertIn("干上がった船溜まり", images)

            music = common.read_json(common.definition_path("music"))
            speech = common.read_json(common.definition_path("speech"))
            music["items"][0]["adoption"] = "adopted"
            speech["items"][-1]["adoption"] = "rejected"
            speech["decisions"] = [{"date": "2026-12-11", "by": "担当者", "text": "音声の決定"}]
            paths = {}
            for kind, document in (("music", music), ("speech", speech)):
                path = root / f"{kind}.json"
                path.write_text(common.json_text(document), encoding="utf-8")
                paths[kind] = path
            with patch.object(build_gallery, "definition_path", side_effect=paths.__getitem__):
                sounds = build_gallery.audio_gallery(root, root / "assets/audio/README.md")
            self.assertTrue(sounds.startswith(
                f"{build_gallery.NOTICE}\n\n# 音声素材\n\n## 決定事項\n\n"
                "- 2026-12-10(本人): 世界観は A案(潮汐港湾都市)に決定。数分の曲のモデルは lyria-3.5 を使う。\n"
                "- 2026-12-11(担当者): 音声の決定\n\n| ID |"
            ))
            self.assertIn("| `menu_theme_draft` | 【採用】メニュー曲の試作", sounds)
            self.assertIn("| `ann_overtime` | 【不採用の案】延長戦", sounds)
            self.assertIn("### 【不採用の案】延長戦", sounds)
            self.assertIn("船体を叩くような金属の打楽器", sounds)
            self.assertIn("予備。ルール(ラウンド制・延長の有無)が決まるまでゲームには組み込まない", sounds)
