"""Kite の外装用の色、法線、遮蔽・粗さ・金属度を同じ座標で生成する。"""
from pathlib import Path
import sys

import numpy as np
from scipy.ndimage import gaussian_filter

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "maps"))
from harbor.ktx import write

OUTPUT = Path(__file__).resolve().parents[2] / "assets/textures/kite"
SIZE = 1024
# client/src/livery.rs と共通。上半分が側面、下半分が上面。
SPAN = 640
OFFSET = 540
BASE = 116
INK = (30, 46, 62)
TEAL = (51, 99, 125)
PEARL = (224, 230, 220)
EMBER = (255, 116, 38)
ICE = (134, 232, 237)


def logo(x, y):
    """HUD の VK-7 を 5 × 7 の自作の角文字で表す。"""
    result = np.zeros_like(x, dtype=bool)
    shapes = [
        (17, 17, 17, 17, 17, 10, 4), (17, 18, 20, 24, 20, 18, 17),
        (0, 0, 0, 14, 0, 0, 0), (31, 1, 2, 4, 8, 8, 8)
    ]
    # 文字のある小領域だけで行と列を引く。
    col, row = np.floor(x).astype(int), np.floor(y).astype(int)
    usable = (row >= 0) & (row < 7) & (col >= 0) & (col < len(shapes) * 7) & (col % 7 < 5)
    bits = np.array(shapes)[col[usable] // 7, row[usable]]
    result[usable] = (bits >> (4 - col[usable] % 7)) & 1
    return result


def main():
    # 単位は mm。装飾は外装の UV にのみ描き、元の GLB は変更しない。
    t = (np.arange(SIZE, dtype=np.float32) + 0.5) * (SPAN / SIZE)
    x, v = np.meshgrid(t - OFFSET, t)
    y = BASE - v
    side = v < SPAN * 0.5
    deck = v - SPAN * 0.75
    rng = np.random.default_rng(1711)
    grain = rng.standard_normal(x.shape, dtype=np.float32)
    brush = gaussian_filter(grain, (0.36, 6.)) * 4
    mottling = gaussian_filter(grain, 5.) * 17
    color = np.empty((*x.shape, 3), dtype=np.float32)
    metal = np.empty_like(x)
    rough = np.empty_like(x)
    height = np.empty_like(x)

    def layer(mask, rgb, level, gloss=0.43, metallic=0.53):
        color[mask] = np.array(rgb) / 255.
        height[mask] = level
        metal[mask] = metallic
        rough[mask] = gloss

    layer(np.ones_like(side), (86, 119, 145), 0.)
    # 斜めの切り返し、白い縁、半艶の濃紺パネル。
    turn = x + y * 0.58
    layer(side & (turn < -171.), PEARL, 0.05, 0.37, 0.31)
    layer(side & (turn < -210.), TEAL, 0.)
    layer(side & (turn < -322.), INK, -0.13)
    layer(side & (turn > -35.), (42, 66, 89), 0.)
    layer(side & (np.abs(turn + 201.) < 3.5), EMBER, 0.2, 0.34)
    layer(side & (np.abs(turn + 178.) < 1.7), INK, 0.14)
    layer(side & (np.abs(turn + 40.) < 2.2), PEARL, 0.04)
    layer(side & (y < 19.), INK, -0.45)
    layer(side & (np.abs(y - 19.) < 0.98), (135, 159, 167), 0.12)
    layer(side & (y > 71.), PEARL, 0.08)
    layer(side & (np.abs(y - 70.) < 1.1), INK, -0.27)
    # 斜線のあるくぼみとエナメルの飾り帯。
    grooves = (x - 0.65 * y) % 11.
    inset = (x < -276.) & (y > 23.) & (y < 60.)
    layer(inset & (grooves < 4.), (19, 31, 45), -0.65, 0.68, 0.28)
    layer(inset & (grooves < 1.), (108, 133, 144), -0.18)
    layer((x < -300.) & (y > 63.) & (y < 67.), EMBER, 0.05)
    panel = (turn > -166.) & (turn < -51.) & (y > 30.) & (y < 65.)
    layer(panel, INK, -0.46, 0.58)
    layer(panel & (y > 32.) & (y < 63.) & (turn > -163.) & (turn < -54.), (43, 73, 92), -0.16)
    layer(logo((x + 175. + (y - 42.) * 0.16) / 2.63, (58. - y) / 2.63), PEARL, 0.07, 0.41, 0.2)
    layer(panel & (turn > -72.) & (turn < -58.) & (y > 40.) & (y < 58.) & (y % 5. < 2.8), EMBER, 0.05)
    layer(panel & (y > 35.) & (y < 37.2) & (turn < -96.), ICE, 0.)
    ticks = (y > 23.) & (y < 27.5) & (x > -166.) & (x < -76.)
    layer(ticks & (x % 4.4 < 1.6), PEARL, 0.09)
    layer((turn > -25.) & (turn < 53.) & (y > 37.) & (y < 42.), EMBER, 0.1)
    # 上面には細い縁取りを重ね、材質の異なる部位でも同じ UV を使う。
    edge = np.abs(deck)
    layer(~side, (45, 67, 85), 0., 0.40, 0.72)
    layer(edge < 28., (166, 187, 196), 0., 0.33, 0.72)
    layer(edge < 24., TEAL, 0.2)
    layer(edge < 21., INK, 0.1, 0.38)
    layer((edge < 20.) & (x < -224.), PEARL, 0., 0.53, 0.25)
    layer((edge < 12.) & (x < -224.), TEAL, -0.4)
    layer((edge < 4.5) & (x < -224.), EMBER, -0.2)
    layer((edge < 20.) & (x > -438.) & (x < -401.), INK, 0.)
    layer((edge > 14.) & (edge < 17.) & (x > -401.) & (x < -237.), INK, -0.3)
    layer((edge > 24.) & (edge < 26.) & (x > -198.), EMBER, 0.09)

    # 同じアトラスの上下の空きに、濃色の部材の研磨面と縁の象嵌を収める。
    track = np.abs(v - 366.)
    layer(track < 52., (60, 74, 85), -0.16, 0.42, 0.67)
    layer(track < 20., (111, 131, 143), -0.14, 0.48, 0.60)
    layer(track < 14., (73, 89, 106), 0., 0.43, 0.56)
    layer(track < 8., (51, 64, 78), -0.07, 0.46, 0.58)
    layer((track < 5.) & (x < -210.), EMBER, 0.12)
    layer((track < 18.) & (np.abs(x + 66.) < 18.), INK, 0.)
    layer((track < 16.) & (np.abs(x + 80.) < 1.7), EMBER, 0.04)
    layer((track < 12.) & (x > -78.) & (x < -52.) & ((x + track * 0.61) % 8. < 2.6), PEARL, 0.06)
    layer(v > 552., (44, 63, 76), 0., 0.51, 0.66)
    layer((v > 572.) & (v < 578.), (113, 145, 149), 0.1)
    layer((v > 584.) & (v < 588.), EMBER, 0.09)
    layer((v > 591.) & (v < 613.) & ((x + 0.6 * v) % 7. < 3.), INK, -0.32)
    layer((v > 555.) & (v < 621.) & (np.abs(x + 480.) < 14.), INK, -0.28)
    layer((v > 568.) & (v < 582.) & (np.abs(x + 480.) < 9.) & (x % 7. < 4.), ICE, 0.05)

    # 凹部に残る汚れ、塗膜の擦れ、方向性のある微細な研磨跡。
    smooth = gaussian_filter(height, 0.85)
    recess = np.maximum(gaussian_filter(height, 2.4) - height, 0.)
    wear = np.clip((height - smooth) * 1.6 + mottling * 0.16 - 0.13, 0., 0.75)
    scratches = np.maximum(0., brush - 1.42)
    value = 1. + 0.038 * grain + 0.044 * brush + 0.032 * mottling
    color *= value[..., None]
    color += (wear * 0.27 + scratches * 0.15)[..., None]
    ao = np.clip(1. - 1.13 * recess, 0.46, 1.)
    rough += 0.04 * grain + 0.033 * mottling + 0.04 * brush
    dy, dx = np.gradient(smooth + brush * 0.026 + grain * 0.04)
    write("color", color, srgb=True, output=OUTPUT)
    write("normal", np.stack((-dx, -dy, np.full_like(x, 0.72)), axis=-1), normals=True, output=OUTPUT)
    write("orm", np.stack((ao, rough, metal), axis=-1), output=OUTPUT)


if __name__ == "__main__":
    main()
