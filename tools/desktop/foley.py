"""銃声、装填、足音を固定シードと数式だけから合成する。必要な外部ツールは FFmpeg。"""
import argparse
import array
import math
from pathlib import Path
import random
import subprocess
import sys

RATE = 44100
OUTPUT = Path(__file__).resolve().parents[2] / "assets/desktop"


class Clip:
    def __init__(self, duration, seed):
        self.samples = [0.] * round(duration * RATE)
        self.rng = random.Random(seed)

    def burst(self, start, gain, decay, low, high, attack=.00055):
        """上下2つの1次フィルタで帯域を選び、低い帯域の音量を補正する。"""
        a, b = (1. - math.exp(-math.tau * f / RATE) for f in (low, high))
        slow = fast = 0.
        first = round(start * RATE)
        scale = gain / math.sqrt(b)
        for i in range(first, min(len(self.samples), first + round(decay * RATE * 7))):
            t = (i - first) / RATE
            n = self.rng.uniform(-1., 1.)
            slow += a * (n - slow)
            fast += b * (n - fast)
            env = min(1., t / attack) * math.exp(-t / decay)
            self.samples[i] += (fast - slow) * scale * env

    def tone(self, start, gain, decay, frequency, drop=0.):
        first = round(start * RATE)
        for i in range(first, min(len(self.samples), first + round(decay * RATE * 7))):
            t = (i - first) / RATE
            angle = math.tau * (frequency * t + drop * .009 * (1. - math.exp(-t / .009)))
            self.samples[i] += gain * math.sin(angle) * math.exp(-t / decay)

    def latch(self, start, pitch, level=1.):
        self.burst(start, level, .007, 500, 9200)
        self.burst(start + .002, .68 * level, .012, 90, 1400)
        for hz, volume, length in [(372, .48, .017), (1271, .31, .012), (3348, .19, .021)]:
            self.tone(start, volume * level, length, hz * pitch, 0.14 * hz)

    def pcm(self):
        peak = max(map(abs, self.samples))
        out = array.array("h")
        # リミッターの後にも圧縮時のピーク用に余白を残し、末尾のクリックを防ぐ。
        for i, value in enumerate(self.samples):
            fade = min(1., (len(self.samples) - i - 1) / (.015 * RATE))
            out.append(round(23400 * fade * math.tanh(value * 1.85 / peak)))
        if sys.byteorder != "little":
            out.byteswap()
        return out.tobytes()


def shot(seed, pitch, decay, delay):
    """破裂音、低音の芯、遊底の戻る音、屋外の短い初期反射。"""
    c = Clip(.48, seed)
    c.burst(0., 2.8, .012, 1100, 13200)
    c.burst(.001, 2.2, decay, 200 * pitch, 3100 * pitch)
    c.burst(.004, 1.55, decay * 1.5, 54, 420 * pitch)
    c.tone(0., 1.6, decay * .86, 79 * pitch, 215 * pitch)
    c.tone(.002, .57, .015, 221 * pitch, 540)
    c.latch(delay, pitch, .65)
    c.latch(delay + .011, pitch * 1.7, .3)
    for at, level in [(.042, .37), (.083, .21), (.129, .14), (.179, .075)]:
        c.burst(at, level, .052, 81, 1670, .0038)
        c.burst(at + .003, level * .46, .039, 220, 5300, .0011)
    return c


def release(seed, pitch):
    c = Clip(.34, seed)
    c.burst(.003, .85, .093, 140, 3500, .042)
    c.latch(.052, pitch)
    c.latch(.095, pitch * .75, .82)
    c.burst(.102, .59, .083, 530, 3900, .026)
    c.tone(.115, .30, .035, 260 * pitch, 56.)
    return c


def steps(material, seed):
    c = Clip(.34, seed)
    c.burst(0., .94, .034, 45, 360)
    c.tone(.003, .49, .029, 75, 88.)
    c.burst(.047, .64, .041, 130, 1560, .006)
    if material == "steel":
        c.burst(.002, .86, .013, 800, 7700)
        for hz, gain in [(165, .47), (336, .31), (775, .22), (1923, .09)]:
            c.tone(.006, gain, .062, hz)
    elif material == "wood":
        for at, hz in [(.006, 192), (.011, 305), (.057, 468)]:
            c.tone(at, .49, .032, hz, 14.)
        c.burst(.051, .35, .031, 600, 5500)
    elif material == "canvas":
        c.burst(0., .79, .083, 280, 1800, .037)
        c.burst(.042, .29, .059, 1150, 3700, .018)
    else:
        c.burst(.005, .7, .03, 340, 5300, .002)
        for _ in range(16):
            c.burst(c.rng.uniform(.017, .128), .20, .005, 1200, 8500)
    return c


def clips():
    for seed, (name, pitch, decay, delay) in enumerate([
            ("kite", 1., .049, .058), ("moth", 1.34, .031, .041),
            ("wren", .84, .039, .069)], 321):
        yield name + "_shot", shot(seed, pitch, decay, delay)
        yield name + "_release", release(seed + 3, pitch)
    c = Clip(.16, 97)
    c.latch(.005, 1.57)
    yield "empty", c
    c = Clip(.22, 98)
    c.latch(.004, .72)
    c.burst(.001, 1.2, .031, 80, 610)
    c.latch(.039, 1.14, .43)
    yield "seat", c
    c = Clip(.23, 99)
    c.burst(.001, .7, .039, 710, 6700, .012)
    c.latch(.026, 1.5, .81)
    c.latch(.083, .83)
    yield "rack", c
    for seed, material in enumerate(["concrete", "steel", "wood", "canvas"], 41):
        yield "step_" + material, steps(material, seed)
    c = Clip(.32, 111)
    c.tone(.002, .82, .067, 59, 70.)
    c.burst(.001, .9, .065, 36, 390)
    c.burst(.031, .63, .076, 160, 2200, .014)
    yield "land", c


def generate(out):
    out.mkdir(exist_ok=True, parents=True)
    for name, clip in clips():
        subprocess.run([
            "ffmpeg", "-v", "error", "-y", "-f", "s16le", "-ar", str(RATE),
            "-ac", "1", "-i", "-", "-map_metadata", "-1", "-fflags", "+bitexact",
            "-flags:a", "+bitexact", "-c:a", "libvorbis", "-q:a", "5", out / (name + ".ogg"),
        ], input=clip.pcm(), check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=OUTPUT)
    generate(parser.parse_args().out)
