"""保守用の番号・警戒色・溝など、港の平面ディテールを1枚に収める。"""
import numpy as np

from ktx import write
from surfaces import Tile, grid, smooth

# 外部フォントに依存しない、角を落とした型紙。座標系は 10 × 14。
STROKES = {
    "0": [(3, 1), (7, 1), (9, 3), (9, 11), (7, 13), (3, 13), (1, 11), (1, 3), (3, 1)],
    "1": [(1, 4), (5, 1), (5, 13)],
    "2": [(1, 3), (3, 1), (7, 1), (9, 3), (9, 5), (1, 11), (1, 13), (9, 13)],
    "7": [(1, 1), (9, 1), (9, 3), (3, 13)],
    "G": [(9, 4), (9, 3), (7, 1), (3, 1), (1, 3), (1, 11), (3, 13), (9, 13), (9, 7), (5, 7)],
    "T": [(0, 1), (10, 1), (5, 1), (5, 14)],
    "P": [(1, 14), (1, 1), (7, 1), (9, 3), (9, 6), (7, 8), (1, 8)],
}


def stencil(x, y, text, width):
    u = ((x - 0.5) / width + 0.5) * (len(text) * 12 - 2)
    v = (y - 0.11) * 18
    mask = np.zeros_like(x, dtype=bool)
    for i, glyph in enumerate(text):
        path = STROKES[glyph]
        for (ax, ay), (bx, by) in zip(path, path[1:]):
            dx, dy = bx - ax, by - ay
            mx, my = u - i * 12 - ax, v - ay
            weight = ((mx * dx + my * dy) / (dx * dx + dy * dy)).clip(0, 1)
            mask |= (mx - weight * dx) ** 2 + (my - weight * dy) ** 2 < 1.34
    return mask & (v > 0) & (v < 14) & (np.abs(v - 9.6) > 0.21)


def markings():
    t = Tile(1024, 884)
    y, x = np.indices((256, 512), dtype=np.float32) + 0.5
    u, v = (x - 8) / 496, (y - 8) / 240
    atlas = np.zeros((1024, 1024, 4), dtype=np.float32)
    ink = np.array([229, 221, 194])
    dark = np.array([31, 40, 43])
    # 余白を設け、ミップ階層で隣の区画が入りにくくする。
    def put(index, color, alpha=1):
        a, b = divmod(index, 2)
        cell = atlas[256*a:256*a+256, 512*b:512*b+512]
        cell[..., :3] = color
        cell[..., 3] = alpha

    chevrons = (5 * u + v * 0.61) % 1 < 0.49
    put(0, np.where(chevrons[..., None], dark, [255, 185, 43]))
    # 排水口。鉄板の縁とスリットの返しで奥行きを出す。
    inner = (grid(u) > 0.036) & (grid(v) > 0.12)
    slots = ((u * 22) % 1 < 0.57) & (grid(v * 2) > 0.062)
    shading = np.where(inner & slots, 0.21, np.where(inner, 0.84, 1.05))
    shading += 0.47 * ((u * 22) % 1 > 0.91) * inner
    shading -= 0.59 * (np.minimum(grid(u) * 4, grid(v)) < 0.046)
    put(1, np.array([94, 102, 101]) * shading[..., None])
    # 2 段目の上下に、左右のクレーンとコンテナの識別番号を入れる。
    half = ((y % 128) - 8) / 112
    left = y < 128
    put(2, dark, np.where(left, stencil(u, half, "G07", 0.90), stencil(u, half, "G02", 0.90)))
    cargo = np.where(left, stencil(u * 1.19 + 0.04, half * 1.65, "TP17", 0.86),
                     stencil(u * 1.19 + 0.04, half * 1.65, "TP21", 0.86))
    cargo |= (u > 0.09) & (u < 0.72) & (abs(half - 0.61) < 0.013)
    cargo |= stencil(u * 2.8 - 0.17, (half - 0.68) * 3.9, "2107", 0.84)
    cargo |= (u > 0.45) & (u < 0.72) & (half > 0.73) & (half < 0.9) & (grid(u * 51) < 0.27)
    put(3, ink, cargo)
    # 番号はシャッターの中央に塗る。鋼板そのものは透かし、陣地の色と錆を残す。
    jamb = grid(u)
    seam = grid(v * 12)
    frame = (jamb < 0.071) | (grid(v) < 0.048)
    stripe = (v > 0.865) & (v < 0.94) & (jamb > 0.074)
    stud = np.hypot((jamb - 0.037) * 1.85, grid(6 * v)) < 0.047
    paint = np.where((seam < 0.080)[..., None], [29, 45, 54], [127, 149, 153])
    paint = np.where(frame[..., None], dark, paint)
    paint = np.where(((abs(jamb - 0.064) < 0.008) | stud)[..., None], [157, 160, 148], paint)
    paint = np.where(stripe[..., None],
                     np.where(chevrons[..., None], dark, [244, 169, 37]), paint)
    for index, number in [(4, "01"), (5, "02")]:
        digits = stencil(u, v * 1.87 - 0.32, number, 0.69)
        put(index, np.where(digits[..., None], ink, paint),
            frame | stripe | digits | (seam < 0.12))
    # 通風口と遠景倉庫の連窓。
    frame = np.minimum(grid(u) * 2, grid(v))
    slat = (0.5 + 0.5 * np.cos(11 * v * 6.283)) ** 4
    vent = np.where(frame > 0.08, 0.22 + 0.80 * slat, 1.02)
    put(6, np.array([85, 102, 103]) * np.where(frame < 0.028, 0.21, vent)[..., None])
    windows = (grid(u * 8) > 0.052) & (grid(v * 2) > 0.066)
    glass = np.array([138, 182, 202]) * (1.16 - 0.66 * v[..., None])
    lit = ((np.floor(u * 8) + np.floor(v * 2) * 3) % 7 == 2)
    glass = np.where(lit[..., None], [242, 212, 157], glass)
    put(7, np.where(windows[..., None], glass, dark))
    wear = t.field(20, 5) + 0.75 * t.grit
    atlas[..., :3] *= (1 + 0.091 * wear[..., None]) / 255
    atlas[:768, :, 3] *= smooth(2.53, 1.85, wear[:768])
    return atlas


if __name__ == "__main__":
    write("marks", markings(), srgb=True)
