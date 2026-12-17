"""Moth「航跡」と Wren「暁」。短い銃の外装を1枚の材質に同居させる。"""
from pathlib import Path
import sys

import numpy as np
from scipy.ndimage import gaussian_filter, maximum_filter, minimum_filter

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "maps"))
from harbor.ktx import write

OUTPUT = Path(__file__).resolve().parents[2] / "assets/textures/compact"
# 座標は mm。折れ線の始点を左上とし、字形の輪郭までの距離を使う。
GLYPHS = {
    "M": [[(0, 14), (0, 0), (6, 8), (12, 0), (12, 14)]],
    "T": [[(0, 0), (12, 0)], [(6, 0), (6, 14)]],
    "-": [[(3, 7), (9, 7)]],
    "9": [[(1, 14), (9, 14), (11, 12), (11, 2), (9, 0), (2, 0),
           (0, 2), (0, 6), (2, 8), (11, 8)]],
    "W": [[(0, 0), (2, 14), (6, 7), (10, 14), (12, 0)]],
    "R": [[(0, 14), (0, 0), (9, 0), (11, 2), (11, 6), (9, 8),
           (0, 8)], [(6, 8), (12, 14)]],
    "2": [[(0, 0), (9, 0), (11, 2), (11, 5), (0, 13), (0, 14), (12, 14)]],
}


def label(x, y, text):
    zone = (x > -4) & (x < 74) & (y > -3) & (y < 18)
    u, v = x[zone] + y[zone] * 0.12, y[zone]
    d = np.full_like(u, 3.)
    for i, glyph in enumerate(text):
        for stroke in GLYPHS[glyph]:
            for (a, b), (c, e) in zip(stroke, stroke[1:]):
                p, q = u - i * 18 - a, v - b
                dx, dy = c - a, e - b
                t = np.clip((p * dx + q * dy) / (dx**2 + dy**2), 0., 1.)
                d = np.minimum(d, np.hypot(p - dx * t, q - dy * t))
    zone[zone] = d < 1.5
    return zone


def main():
    t = (np.arange(1024, dtype=np.float32) + 0.5) / 2.
    x, y = np.meshgrid(t, t)
    color = np.empty((*x.shape, 3), dtype=np.float32)
    height, rough, metal = [np.empty_like(x) for _ in range(3)]

    def layer(mask, rgb, h=0., r=0.42, m=0.43):
        color[mask] = np.asarray(rgb, dtype=np.float32) / 255.
        height[mask], rough[mask], metal[mask] = h, r, m

    # 上半分は Moth。アルマイトの青黒い地、湾岸の等深線、緑の安全帯。
    dark, steel, chalk = (15, 26, 36), (155, 182, 191), (226, 245, 232)
    green, brass = (50, 218, 162), (223, 162, 68)
    layer(..., (29, 57, 68))
    chart = (y + 4.8 * np.sin(0.064 * x + y * 0.12)
             + 2.5 * np.sin(0.084 * x + 0.17 * y)) % 11.
    layer(chart < 1.7, (47, 120, 128), 0.14, 0.31, 0.73)
    slope = x - y * 0.47
    layer((slope % 117.) < 16., dark, -0.21)
    layer((slope % 117.) < 4., green, 0.13)
    layer(((slope + 4.) % 117.) < 2., steel, 0.17, 0.23, 0.89)
    deck = np.abs(y - 222.)
    layer(deck < 38., dark, -0.18, 0.49)
    layer(deck < 28., (63, 82, 91), 0.12, 0.34, 0.75)
    layer(deck < 23., (18, 35, 42), -0.05)
    layer((deck < 19.) & (deck > 16.), green, 0.16)
    layer((deck < 12.) & ((x + deck) % 22. < 3.5), steel, 0.05, 0.39, 0.72)
    # 下半分は Wren。焼き付けた赤銅色に斜めのローレットと真鍮の目盛り。
    slide = y >= 261.
    layer(slide, (65, 41, 42), -0.04, 0.38, 0.63)
    layer(slide & ((x - 0.44 * y) % 13. < 5.), (110, 64, 45), 0.16, 0.32, 0.78)
    layer(slide & (np.abs(y - 302.) < 27.), (131, 68, 35), 0.08)
    layer(slide & (np.abs(y - 324.) < 2.), brass, 0.15, 0.24, 0.83)
    spine = np.abs(y - 401.)
    layer(spine < 50., (51, 54, 64), 0.04, 0.36, 0.71)
    layer(spine < 34., (105, 61, 45), 0.07)
    layer(spine < 24., dark, -0.16, 0.47)
    layer((spine < 26.) & (spine > 23.), brass, 0.1, 0.24, 0.83)
    layer((spine < 17.) & ((x + spine) % 20. < 2.5), (203, 103, 43), 0.11)
    # 立体的な銘板と左右で向きの揃う型番。別モデルの文字を使い回さない。
    for cx, cy, text, accent in [(232., 74., "MT-9", green), (256., 303., "WR-2", brass)]:
        u, v = x - cx + (y - cy) * 0.12, y - cy
        rim = np.maximum(np.abs(u) - 54., np.abs(v) - 15.)
        layer(rim < 3., dark, -0.27)
        layer(rim < 0., steel, 0.04, 0.32, 0.82)
        layer(rim < -1.4, dark, -0.15)
        layer(label(x - cx + 35., v + 7., text), chalk, 0.21, 0.32, 0.16)
        layer((np.abs(u) > 40.) & (np.abs(u) < 47.) & (np.abs(v) < 9.)
              & ((v + 9.) % 7. < 4.5), accent, 0.16)
    # 握りの布と金属の摩耗で反射を変える。ノイズは素材生成時の一度だけ。
    weave = y > 451.
    layer(weave, (23, 33, 47), 0., 0.63, 0.08)
    layer(weave & (((x + y) % 6. < 3.) ^ ((x - y) % 6. < 3.)),
          (47, 61, 72), 0.18, 0.51, 0.09)
    grain = np.random.default_rng(1807).standard_normal(x.shape, dtype=np.float32)
    brush = gaussian_filter(grain, (0.73, 8.)) * 6.
    edges = maximum_filter(height, 5) - minimum_filter(height, 5)
    worn = np.clip(edges * 2.1 + grain * 0.25 + brush * 0.18 - 0.98, 0., 0.68)
    worn[weave] = 0.
    color += (0.76 - color) * worn[..., None]
    color *= (1. + grain * 0.017 + brush * 0.036)[..., None]
    metal += worn * (0.94 - metal)
    h = gaussian_filter(height - 0.17 * worn, 0.72)
    ao = np.clip(1. - gaussian_filter(h, 2.5) + h, 0.48, 1.)
    dy, dx = np.gradient(h + brush * 0.015, 0.5)
    normal = np.stack((-dx, -dy, np.ones_like(x)), axis=-1)
    rough += grain * 0.017 + brush * 0.04
    write("color", color.clip(0., 1.), srgb=True, output=OUTPUT)
    write("normal", normal, normals=True, output=OUTPUT)
    write("orm", np.stack((ao, rough.clip(0., 1.), metal), axis=-1), output=OUTPUT)


if __name__ == "__main__":
    main()
