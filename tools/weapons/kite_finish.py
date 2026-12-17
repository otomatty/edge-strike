"""VK-7「潮目」。色、法線、AO・粗さ・金属度を一つの模様から作る。"""
from pathlib import Path
import sys

import numpy as np
from scipy.ndimage import gaussian_filter, maximum_filter, minimum_filter

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "maps"))
from harbor.ktx import to_linear, to_srgb, write

OUTPUT = Path(__file__).resolve().parents[2] / "assets/textures/kite"
SIZE = 2048
# client/src/livery.rs と同じ投影範囲。描画用の座標の単位は mm。
SPAN, OFFSET, BASE = 640, 540, 116
INK = (15, 33, 50)
DEEP = (13, 58, 82)
JADE = (25, 142, 153)
SEA = (65, 199, 195)
CHALK = (241, 246, 225)
AMBER = (255, 122, 35)
COPPER = (211, 129, 62)
ICE = (149, 242, 237)
ALLOY = (170, 195, 204)


def wordmark(x, y):
    """角を落とした斜体の自作マーク。点列をたどる太い線を距離場で抜く。"""
    out = np.zeros_like(x, dtype=bool)
    zone = (x >= -190) & (x <= -93) & (y >= 34) & (y <= 63)
    v = y[zone] - 39.0
    u = x[zone] + 182.0 - 0.115 * v
    marks = [
        [(2, 19), (8, 1), (12, 1), (18, 19)],
        [(25, 1), (25, 19)], [(26, 10), (30, 10), (40, 19)],
        [(30, 10), (39, 1)], [(45, 10), (52, 10)],
        [(59, 18), (73, 18), (73, 16), (63, 1)],
    ]
    for stroke in marks:
        for (x0, y0), (x1, y1) in zip(stroke, stroke[1:]):
            a, b = x1 - x0, y1 - y0
            t = np.clip(((u-x0)*a + (v-y0)*b) / (a*a+b*b), 0., 1.)
            out[zone] |= (u-x0-t*a)**2 + (v-y0-t*b)**2 <= 2.18**2
    return out


def waves(u, v):
    """互い違いに並ぶ波の輪。複数の塗装面で同じ連続柄を使う。"""
    x = (u + 16.) % 32. - 16.
    y = v % 20.
    front = np.hypot(x, y)
    rear = np.hypot(16. - np.abs(x), (y + 10.) % 20.)
    return np.where(y < 10., np.where(front < 16., front, rear),
                    np.where(rear < 16., rear, front))


def lacquer(x, v):
    """塗り重ねたエナメルと金属の縁をレイヤーごとに記録する。"""
    color = np.empty((*x.shape, 3), dtype=np.float32)
    rough, metal, height = [np.empty_like(x) for _ in range(3)]

    def coat(mask, rgb, level, roughness=0.39, metallic=0.27):
        color[mask] = np.asarray(rgb, dtype=np.float32) / 255.
        height[mask] = level
        rough[mask] = roughness
        metal[mask] = metallic

    def band(value, center, width):
        return np.abs(value - center) < width * 0.5

    coat(..., (39, 64, 83), 0.)
    y = BASE - v
    side = v < 180.
    slope = x + 0.58 * y
    wave = waves(x, y)
    # 鉄紺の地に、青緑と真鍮の波を重ねる。
    coat(side, DEEP, 0.08)
    coat(side & (wave < 13.), (22, 92, 112), 0.03)
    coat(side & band(wave, 12.6, 1.25), SEA, 0.18, 0.32, 0.52)
    coat(side & band(wave, 9., 0.95), JADE, 0.11)
    coat(side & band(wave, 5.9, 0.8), (42, 126, 144), 0.09)
    coat(side & (y < 18.), INK, -0.44, 0.59)
    coat(side & (y > 70.), CHALK, 0.15, 0.35, 0.18)
    coat(side & band(y, 69., 1.4), COPPER, 0.13, 0.31, 0.91)
    coat(side & band(y, 19., 1.8), ALLOY, 0.1, 0.3, 0.79)
    coat(side & (x < -274.) & band(y, 63., 4.9), AMBER, 0.12)
    # 斜めの切り返し。浅い溝に白磁、銅、朱の細帯を入れる。
    stripe = side & (slope < -167.) & (slope > -217.)
    coat(stripe, INK, -0.33, 0.49, 0.48)
    coat(stripe & band(slope, -186., 28.), CHALK, 0.17, 0.31, 0.16)
    coat(stripe & band(slope, -179., 3.2), DEEP, 0.08)
    coat(stripe & band(slope, -194., 7.4), AMBER, 0.23)
    coat(stripe & band(slope, -205., 2.2), COPPER, 0.16, 0.27, 0.92)
    coat(stripe & band(slope, -211., 1.2), ICE, 0.08)
    # 面取りした銘板と、細い目盛りを収めた青い溝。
    corner = np.abs(slope + 109.) + np.abs(y - 48.) * 0.45
    rim = np.maximum.reduce((np.abs(slope + 109.) - 59., np.abs(y - 48.) - 19., corner - 65.))
    coat(rim < 1., INK, -0.41, 0.56)
    coat(rim < -0.4, ALLOY, 0.05, 0.32, 0.87)
    coat(rim < -1.6, (12, 38, 55), -0.21, 0.33)
    coat((rim < -2.3) & ((x + y*0.86) % 4.9 < 1.4), (22, 56, 76), -0.25)
    sign = wordmark(x, y) & (rim < -1.75)
    coat(sign, CHALK, 0.19, 0.29, 0.14)
    marker = (rim < -3.) & band(slope, -65.5, 15.) & band(y, 48., 20.)
    coat(marker & ((y-38.) % 7. < 4.6), AMBER, 0.22, 0.27)
    coat((rim < -3.) & band(y, 34.3, 1.6) & (slope < -88.), ICE, 0.12)
    stripe = band(y, 24.5, 5.) & band(slope, -108., 94.)
    coat(stripe, INK, -0.27, 0.54)
    coat(stripe & (x % 4.7 < 1.85), ALLOY, 0.04, 0.33, 0.77)
    coat(stripe & (x % 23.5 < 1.85), AMBER, 0.1)
    for c, ink, width in [(-45., INK, 6.), (-45., CHALK, 2.9), (-38., AMBER, 3.)]:
        coat(side & band(slope, c, width), ink, 0.14)
    coat(side & (slope > -26.) & band(y, 38., 6.), AMBER, 0.06)
    coat(side & (slope > -40.) & band(y, 22.3, 1.5), SEA, 0.06)
    # 上面に沿う縁取りと緑青色のヘアライン。
    deck = np.abs(v - 480.)
    coat(deck < 51., (67, 96, 112), 0., 0.39, 0.8)
    coat(deck < 29., CHALK, 0.08, 0.31)
    coat(deck < 24., JADE, 0.12)
    coat(deck < 21., (22, 58, 72), -0.15, 0.46)
    coat((deck < 21.) & band(waves(x, deck), 11., 1.6), SEA, 0.07, 0.31, 0.65)
    coat(band(deck, 18., 1.6), COPPER, 0.14, 0.28, 0.95)
    coat((deck < 13.) & (x < -224.), INK, -0.34)
    coat((deck < 5.2) & (x < -224.), AMBER, 0.14)
    coat(band(deck, 26., 1.65), AMBER, 0.11)
    # 天面の帯を連続させ、斜めから見える広い面にも摩耗を残す。
    track = np.abs(v - 366.)
    coat(track < 47., (40, 57, 71), -0.19, 0.41, 0.76)
    coat(track < 21., ALLOY, -0.1, 0.34, 0.85)
    coat(track < 17., (26, 56, 69), -0.11, 0.39, 0.44)
    coat(band(track, 14.9, 1.5), COPPER, 0.06, 0.32, 0.9)
    coat(track < 12., (35, 104, 117), 0., 0.34)
    coat((track < 12.) & band(waves(x, v-366.), 12., 1.6), ICE, 0.15)
    coat(track < 6., (15, 35, 52), -0.21, 0.47)
    coat((track < 4.8) & (x < -210.), AMBER, 0.03)
    coat((track < 5.9) & (x >= -210.) & ((x + track * 0.86) % 12. < 4.8), SEA, 0.08)
    coat((track < 17.) & band(x, -66., 31.), INK, -0.04)
    coat((track < 14.) & band(x, -78., 2.4), AMBER, 0.08)
    coat((track < 11.) & band(x, -63., 21.) & ((x + track*0.67) % 8. < 3.6), CHALK, 0.14)
    # 外縁を暗い銀で細く縁取り、白と青緑の象嵌を入れる。
    coat(v > 552., (47, 76, 90), 0.04, 0.42, 0.78)
    coat((v > 552.) & band(waves(x, v), 13., 1.2), (70, 111, 133), 0.09, 0.29, 0.77)
    coat(band(v, 575., 4.7), ALLOY, 0.05, 0.27, 0.87)
    coat(band(v, 578., 1.9), COPPER, 0.09, 0.29, 0.95)
    coat(band(v, 586., 3.6), AMBER, 0.13)
    coat(band(v, 602., 21.) & ((x + v*0.6) % 8. < 3.6), INK, -0.19, 0.59)
    cap = band(v, 588., 33.) & band(x, -480., 28.)
    coat(cap, INK, -0.15)
    coat(cap & band(v, 576., 14.) & band(x, -480., 19.) & ((x + 480. + 2.) % 7. < 4.1), ICE, 0.12)
    # 濃色の帯にも青磁の光沢を残す。
    coat(band(v, 572., 1.8) & ~cap, SEA, 0.055, 0.25, 0.58)
    # 織り目の向きで反射の変わるマットな布地。白い帯は立体紋章の頂点色と掛ける。
    weave = band(v, 240., 110.)
    coat(weave, (38, 56, 73), -0.11, 0.65, 0.08)
    twill = ((x + v) % 4.8 < 2.4) ^ ((x - v) % 4.8 < 2.4)
    coat(weave & twill, (51, 73, 88), 0.02, 0.53, 0.13)
    coat(band(v, 306., 19.), (250, 250, 250), 0.08, 0.33, 0.49)
    return color, height, rough, metal


def weather(x, v):
    color, height, rough, metal = lacquer(x, v)
    rng = np.random.default_rng(1711)
    grain = rng.standard_normal(x.shape, dtype=np.float32)
    brush = gaussian_filter(grain, (0.52, 9.)) * 7.3
    mottling = gaussian_filter(grain, 5.7) * 20.
    # ふちにだけ点在する塗膜の欠け、細長く浅い擦れ、くぼみの汚れを別々に作る。
    rim = maximum_filter(height, size=7) - minimum_filter(height, size=7)
    chip = np.clip((rim * 1.84 + mottling * 0.72 + grain * 0.18 - 1.84) * 2., 0., 1.)
    hair = np.clip((np.abs(brush) - 2.17) * 1.23, 0., 1.)
    exposed = np.maximum(chip * 0.88, hair * 0.44)
    # 紋章と布地では金属の下地をのぞかせない。
    exposed[(v > 184.) & (v < 317.)] = 0.
    height -= exposed * 0.115
    metal += exposed * (0.91 - metal)
    rough += exposed * (0.36 - rough)
    color += exposed[..., None] * (np.asarray((0.77, 0.78, 0.76), np.float32) - color)
    smooth = gaussian_filter(height, 1.18)
    recess = np.clip(gaussian_filter(height, 4.5) - smooth, 0., 0.4)
    color *= (1. + 0.018 * grain + 0.025 * brush + 0.032 * mottling - 0.45 * recess)[..., None]
    rough += 0.017 * grain + 0.028 * mottling + 0.036 * brush + 0.31 * recess
    ao = np.clip(1. - 1.22 * recess, 0.5, 1.)
    dy, dx = np.gradient(smooth + brush * 0.014 + grain * 0.012, SPAN / SIZE)
    normal = np.stack((-dx, -dy, np.ones_like(x)), axis=-1)
    normal /= np.linalg.norm(normal, axis=-1, keepdims=True)
    # 未使用の帯には微細なノイズを載せず、圧縮後の転送量を抑える。
    blank = ((v > 180.) & (v < 185.)) | ((v > 416.) & (v < 426.)) | ((v > 533.) & (v < 549.))
    normal[blank] = [0., 0., 1.]
    color[blank] = (0.15, 0.23, 0.27)
    rough[blank] = 0.46
    return color.clip(0., 1.), normal, np.stack((ao, rough.clip(0.17, 0.89), metal), axis=-1)


def half(pixels):
    """High の第2ミップと同じ領域平均。色は必ず線形空間で縮小する。"""
    n = SIZE // 2
    return pixels.reshape(n, 2, n, 2, 3).mean(axis=(1, 3))


def main():
    t = (np.arange(SIZE, dtype=np.float32) + 0.5) * (SPAN / SIZE)
    color, normal, orm = weather(*np.meshgrid(t - OFFSET, t))
    for name, data in [("color", color), ("normal", normal), ("orm", orm)]:
        reduced = to_srgb(half(to_linear(data))) if name == "color" else half(data)
        options = dict(srgb=name == "color", normals=name == "normal", output=OUTPUT)
        write(name, reduced, **options)
        write(name + "_high", data, **options)


if __name__ == "__main__":
    main()
