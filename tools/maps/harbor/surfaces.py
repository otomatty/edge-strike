"""港のコンクリート・塗装鋼板・木材。乱数と周期関数のみで各材質を定義する。"""
import numpy as np
from scipy.ndimage import map_coordinates

from ktx import write

TAU = np.float32(2 * np.pi)


def smooth(a, b, x):
    t = ((x - a) / (b - a)).clip(0, 1)
    return t * t * (3 - 2 * t)


def grid(x):
    """最も近い整数との距離。"""
    return np.abs(x - np.rint(x))


def tint(rgb, value):
    return np.asarray(rgb, dtype=np.float32) * value[..., None]


def mix(a, b, mask):
    return a + (np.asarray(b, dtype=np.float32) - a) * mask[..., None]


class Tile:
    def __init__(self, size, seed):
        self.rng = np.random.default_rng(seed)
        self.size = size
        self.v, self.u = (np.indices((size, size), dtype=np.float32) + 0.5) / size
        self.grit = self.rng.standard_normal(self.u.shape, dtype=np.float32)

    def noise(self, x, y=None):
        """上下左右がつながる粗密を作る。x, y はタイル内の格子数。"""
        y = x if y is None else y
        samples = self.rng.standard_normal((y, x), dtype=np.float32)
        return map_coordinates(samples, [self.v * y, self.u * x], mode="grid-wrap")

    def field(self, size, octaves, persistence=0.62):
        return sum(self.noise(size << i) * (persistence ** i) for i in range(octaves))

    def save(self, name, color, height, roughness, occlusion, metal=0.):
        # 高さの単位はテクセル。端でも隣タイルを使って局所勾配を求める。
        dx, dy = [(np.roll(height, 1, axis) - np.roll(height, -1, axis)) * 0.5
                  for axis in (1, 0)]
        normal = np.stack([dx, dy, np.ones_like(dx)], axis=-1)
        normal /= np.linalg.norm(normal, axis=-1, keepdims=True)
        # RG 形式だと Bevy は R を粗さ、G を金属度として読む。
        # 遮蔽と共用する ORM は非金属でも B を省かず、すべての段で 0 にする。
        channels = np.broadcast_arrays(occlusion, roughness, metal)
        orm = np.stack(channels, axis=-1).clip(0, 1).astype(np.float32)
        write(name + "_color", color / 255, srgb=True)
        write(name + "_normal", normal, normals=True)
        # 遠方で細かい凹凸がつぶれた分は、鏡面反射を少し広げてちらつきを抑える。
        # GGX の傾きの尺度 α は知覚的粗さの二乗。α² と法線ベクトルを一緒に平均する。
        moments = np.concatenate((orm, normal.astype(np.float32)), axis=-1)
        moments[..., 1] **= 4

        def filtered(size):
            nonlocal moments
            moments = moments.reshape(size, 2, size, 2, -1).mean(axis=(1, 3))
            spread = 1 - (moments[..., -3:] ** 2).sum(axis=-1)
            result = moments[..., :-3].copy()
            result[..., 1] = (moments[..., 1] + 0.25 * spread.clip(0, 0.4)) ** 0.25
            return result[None]

        write(name + "_orm", orm, prefilter=filtered)


def concrete(wall):
    t = Tile(1024, 319 if wall else 307)
    u, v, grit = t.u, t.v, t.grit
    # 型枠を外した打ち放しと、潮で濡れる埠頭の舗装では目地の寸法を変える。
    fine = t.field(80, 3)
    mid = t.field(16, 5)
    broad = t.field(3, 6)
    gravel = t.noise(330)
    hole = smooth(1.45, 2.25, gravel + mid * 0.32 + grit * 0.28)
    pores = smooth(1.22, 1.7, fine + mid * 0.45 + 0.28 * grit)
    columns, rows = (2, 4) if wall else (2, 2)
    du, dv = u * columns, v * rows
    gap = np.minimum(grid(du) / columns, grid(dv) / rows) * t.size
    joint = smooth(2.5, 0.6, gap + fine * 0.38)
    chip = smooth(5.3, 1.9, gap + mid * 1.7 + fine * 1.3 + grit * 0.48)
    rim = smooth(12, 3, gap) - chip
    slab = t.rng.uniform(-1, 1, (rows, columns))[dv.astype(int), du.astype(int)]
    # 岩粒が露出した部分と浅いひび。割れ目は複数の周期ノイズの等高線から選ぶ。
    fracture = t.field(6, 6, 0.42)
    crack = smooth(0.053, 0, np.abs(fracture)) * smooth(0.48, 1.04, mid + broad * 0.5)
    dry = 1 + 0.078 * broad + 0.06 * mid + 0.062 * fine + 0.065 * grit + 0.052 * gravel
    dry += 0.078 * slab + 0.08 * rim - 0.25 * hole - 0.16 * pores
    dry *= 1 - 0.55 * joint - 0.12 * chip - 0.3 * crack
    height = (0.069 * grit + 0.083 * gravel + 0.095 * fine + 0.2 * mid - 0.5 * hole
              - 0.27 * pores - 0.69 * chip - 1.4 * joint - 0.65 * crack)
    occlusion = 1 - 0.38 * joint - 0.18 * chip - 0.24 * hole - 0.35 * crack
    rough = 0.75 + 0.067 * fine + 0.035 * grit + 0.08 * mid
    if wall:
        # 脱型した壁のセパレーター跡、そこから伝う赤錆と雨だれ。
        x = grid(du * 2 + 0.5) / 4
        y = (dv % 1 - 0.32) / rows
        distance = np.hypot(x, y)
        plug = smooth(0.008, 0.005, distance)
        ring = smooth(0.002, 0, abs(distance - 0.008))
        rain = t.noise(185, 7) + t.noise(38, 4) * 0.75
        trail = smooth(0.004, 0.019, y) * smooth(0.15, 0.03, y)
        rust = smooth(0.016, 0, x + 0.004 * rain) * trail * smooth(-1.2, 0.7, mid + fine)
        color = tint([166, 164, 154], dry - rain * 0.046 - 0.63 * plug + 0.13 * ring)
        color = mix(color, [97, 54, 29], 0.68 * rust)
        height += 0.055 * rain + 0.32 * ring - 2.35 * plug
        t.save("wall", color, height, rough, occlusion - 0.5 * plug)
    else:
        # 水たまりの濡れ際と乾いた塩の縁。ハイライト自体は描画時の照明で出す。
        wet_level = t.field(4, 7, 0.53) + 0.17 * mid + 0.04 * fine
        puddle = smooth(0.89, 1.02, wet_level) * (1 - joint)
        wet = smooth(0.36, 1.08, wet_level)
        salt = smooth(0.12, 0, np.abs(wet_level - 0.28))
        rubber = smooth(0.12, 0.02, grid(u * 2 + 0.12 * np.sin(TAU * v)))
        rubber *= smooth(0.17, 0.6, t.noise(130, 4) + 0.25 * mid)
        color = tint([143, 146, 144], dry + 0.106 * salt - 0.25 * rubber)
        color = mix(color, color * [0.44, 0.51, 0.56], wet)
        ripple = t.noise(12, 55)
        height = height * (1 - 0.94 * puddle) + 0.025 * ripple * puddle
        rough = (rough - 0.24 * wet) * (1 - puddle) + 0.11 * puddle
        t.save("quay", color, height, rough, occlusion)


def steel():
    t = Tile(512, 613)
    u, v, grit = t.u, t.v, t.grit
    # 継ぎ目とボルトは同じ板の高さ場と腐食マスクから作る。
    dist = np.minimum(grid(u * 2), grid(v * 2))
    groove = smooth(0.012, 0.004, dist)
    bevel = smooth(0.023, 0.01, dist) - groove
    bolt_d = np.hypot(abs(grid(u * 2) - 0.049), abs(grid(v * 2) - 0.049))
    bolt = smooth(0.014, 0.008, bolt_d)
    edge = smooth(0.008, 0.003, np.abs(bolt_d - 0.016))
    grain = t.field(42, 4)
    fleck = t.field(9, 5)
    stains = t.noise(123, 5) + t.noise(32, 6) + 0.5 * t.noise(233, 14)
    near = smooth(0.16, 0.0, dist)
    corrosion = grain * 0.51 + fleck * 0.65 + near * 1.06 + stains * 0.14 + edge * 1.25
    rust = smooth(1.84, 2.72, corrosion)
    exposed = smooth(1.7, 2.0, corrosion) - rust
    scuff = smooth(1.1, 1.8, t.noise(380, 4)) * smooth(0.4, 1.1, fleck)
    surface = 0.86 + 0.035 * grain + 0.037 * fleck + 0.036 * stains + 0.032 * grit
    color = tint([249, 250, 248], surface)
    color = mix(color, [245, 248, 248], exposed + 0.42 * scuff)
    color = mix(color, tint([181, 116, 71], 1 + 0.23 * grain + 0.14 * grit), rust)
    color *= (1 + 0.16 * bevel + 0.19 * bolt - 0.47 * groove - 0.39 * edge)[..., None]
    height = (0.055 * grain + 0.026 * stains + 0.032 * grit - 1.17 * groove + 0.12 * bevel
              + 1.32 * bolt - 0.43 * edge - 0.21 * exposed + rust * (0.16 * grit - 0.26))
    rough = 0.47 + 0.082 * fleck + 0.045 * grit + 0.032 * stains + 0.31 * rust - 0.13 * scuff
    metal = 0.065 + 0.72 * exposed + 0.68 * bolt + 0.13 * scuff
    t.save("steel", color, height, rough, 1 - 0.51 * groove - 0.31 * edge, metal)


def freight():
    """コンテナの鋼板。GLB の突起と同じ 20 cm 周期で、遠い LOD でも溝が続く。"""
    t = Tile(512, 419)
    u, v = t.u, t.v
    ridge = grid(13 * u - 0.5)
    raised = smooth(0.32, 0.14, ridge)
    rim = smooth(0.08, 0.0, np.abs(ridge - 0.21))
    soot = t.noise(80, 5) + 0.48 * t.noise(212, 9)
    grain = t.field(19, 4)
    worn = t.field(6, 5) + grain * 0.48 + t.grit * 0.23
    seam = smooth(0.082, 0.015, grid(v))
    oxidation = worn + 1.25 * seam + 0.5 * soot + 0.5 * rim
    rust = smooth(1.86, 2.59, oxidation)
    steel = smooth(1.72, 2.02, oxidation) - rust
    paint = 0.82 + 0.1 * raised - 0.075 * seam + 0.04 * grain - 0.042 * soot
    color = tint([249, 247, 244], paint + 0.03 * t.grit)
    color = mix(color, [252, 240, 217], steel)
    color = mix(color, tint([148, 91, 51], 1 + 0.19 * grain), rust)
    height = 2.9 * raised + 0.044 * grain + 0.03 * t.grit - 0.25 * steel - 0.15 * rust
    rough = 0.49 + 0.06 * grain + 0.25 * rust - 0.08 * steel
    t.save("freight", color, height, rough, 0.83 + 0.17 * raised, 0.64 * steel)


def timber():
    t = Tile(512, 511)
    u, v, grit = t.u, t.v, t.grit
    # 木箱の縦板。年輪が節の周囲を回り込むように木目の位相をずらす。
    board = u * 5
    edge = smooth(0.022, 0.006, grid(board))
    knots = np.hypot(grid(board + 0.47), 0.54 * grid(v + t.rng.random(5)[board.astype(int)]))
    growth = (u * 90 + 0.18 * t.noise(8, 4) + 1.9 * np.exp(-knots * 18))
    rings = np.sin(TAU * growth)
    fibers = 0.061 * t.noise(205, 5) + 0.14 * t.noise(32, 3)
    stain = smooth(0.4, 1, t.noise(13, 10) + grit * 0.32)
    tone = 0.94 + fibers + 0.074 * rings - 0.11 * stain + 0.054 * grit
    nail = smooth(0.009, 0.005, np.hypot(grid(board + 0.5) / 5, grid(v + 0.08)))
    tone -= 0.39 * smooth(0.043, 0.01, knots) + 0.51 * (nail + edge)
    color = tint([190, 146, 92], tone)
    height = 0.082 * rings + 0.55 * fibers - 0.93 * edge - 0.43 * nail + 0.06 * grit
    t.save("timber", color, height, 0.77 + fibers * 0.37, 1 - 0.45 * edge, 0.51 * nail)


def canvas():
    t = Tile(256, 271)
    u, v, grit = t.u, t.v, t.grit
    weave = np.sin(TAU * u * 45) * np.sin(TAU * v * 42)
    shade = 0.95 + 0.13 * t.field(6, 4) + 0.08 * grit + 0.17 * weave
    t.save("canvas", tint([201, 184, 148], shade), 0.32 * weave + 0.08 * grit,
           0.87 + 0.04 * grit, 0.86 + 0.14 * weave)


if __name__ == "__main__":
    concrete(False)
    concrete(True)
    steel()
    freight()
    timber()
    canvas()
