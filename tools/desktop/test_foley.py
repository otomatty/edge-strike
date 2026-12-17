"""素材の長さとダイナミックレンジ、配布先を録音機器なしで確かめる。"""
import array
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

from foley import RATE, clips
from package import ASSETS, ROOT


class FoleyTests(unittest.TestCase):
    def test_clips_are_distinct_non_silent_and_in_the_zip(self):
        rendered = dict(clips())
        self.assertEqual(len(rendered), 14)
        pcm = set()
        for name, clip in rendered.items():
            with self.subTest(name=name):
                path = Path("desktop") / (name + ".ogg")
                self.assertIn(path.as_posix(), ASSETS)
                self.assertTrue((ROOT / "assets" / path).read_bytes().startswith(b"OggS"))
                raw = clip.pcm()
                pcm.add(raw)
                self.assertGreater(len(raw), 2 * RATE * .10)
                self.assertLess(len(raw), 2 * RATE * .50)
                self.assertEqual(raw[-2:], b"\0\0")
        self.assertEqual(len(pcm), len(rendered))

    @unittest.skipUnless(shutil.which("ffmpeg"), "波形の復号には FFmpeg が必要")
    def test_decoded_pcm_has_headroom_and_the_expected_duration(self):
        for name, clip in clips():
            with self.subTest(name=name):
                path = ROOT / "assets/desktop" / (name + ".ogg")
                raw = subprocess.check_output([
                    "ffmpeg", "-v", "error", "-i", path, "-f", "f32le", "-",
                ])
                samples = array.array("f", raw)
                if sys.byteorder != "little":
                    samples.byteswap()
                self.assertLess(abs(len(samples) - len(clip.samples)), RATE * .025)
                self.assertTrue(.45 < max(map(abs, samples)) < .95)
                self.assertGreater(sum(x*x for x in samples) / len(samples), .001)
