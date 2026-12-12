"""既存素材を Bevy の標準形式に変換し、短い効果音を数式で合成する。"""
from pathlib import Path
import math
import random
import struct
import subprocess

assets = Path(__file__).resolve().parents[2] / "assets"
out = assets / "desktop"
out.mkdir(exist_ok=True)


def convert(source, dest):
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i",
                    assets / source, out / dest], check=True)


convert("concept/key_visual/kv_a_tidal_port.webp", "port.png")
convert("audio/music/menu_theme_draft.mp3", "menu.ogg")
convert("audio/music/match_theme_final_minute.mp3", "play.ogg")

rng = random.Random(48)
rate = 24000
# 長さ、開始周波数、終了周波数、ノイズの混合率
for name, length, start, end, noise in [
    ("pulse", .15, 310, 52, .65),
    ("step", .10, 90, 54, .25),
    ("hit", .09, 820, 1420, .08),
    ("point", .24, 660, 1350, .02),
    ("click", .055, 610, 860, .05),
    ("reload", .25, 140, 380, .55),
]:
    data = bytearray()
    for i in range(int(rate * length)):
        t = i / rate
        phase = math.tau * t * (start + (end - start) * t / (2 * length))
        sample = math.sin(phase) * (1 - noise) + rng.uniform(-1, 1) * noise
        amplitude = min(1, t * 800) * (1 - t / length) ** 3
        data.extend(struct.pack("<h", round(24000 * amplitude * sample)))
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "s16le",
                    "-ar", str(rate), "-ac", "1", "-i", "-", out / (name + ".ogg")],
                   input=data, check=True)
