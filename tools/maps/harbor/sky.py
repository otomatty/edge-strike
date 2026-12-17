"""海霧の上に広がる雲を、6 面で方向を共有するキューブマップにする。"""
import numpy as np
from scipy.ndimage import map_coordinates, zoom

from ktx import to_linear, write
from surfaces import mix, smooth


def directions(size):
    j, i = (np.indices((size, size), dtype=np.float32) + 0.5) * (2 / size) - 1
    a = np.ones_like(i)
    # 左手系キューブの +X, -X, +Y, -Y, +Z, -Z。+Z 面がゲームの前方。
    xyz = np.array([(a, -j, -i), (-a, -j, i), (i, a, j), (i, -a, -j),
                    (i, -j, a), (-i, -j, -a)])
    xyz /= np.linalg.norm(xyz, axis=1, keepdims=True)
    return xyz.transpose(0, 2, 3, 1)


def cloud_layers(layers=24, size=384):
    """雲の密度と日陰を立体格子で計算する。横方向は周期境界、上下は空に開く。"""
    rng = np.random.default_rng(372)
    t = (np.arange(layers, dtype=np.float32) + 0.5) / layers
    field = np.zeros((layers, size, size), dtype=np.float32)
    for i in range(6):
        freq = 9 << i
        shape = (min(layers, 2 << i), freq, freq)
        noise = rng.standard_normal(shape, dtype=np.float32)
        field += 0.57 ** i * zoom(noise, np.divide(field.shape, shape), order=3,
                                 mode="grid-wrap", grid_mode=True)
    # 平らな雲底から上に向かって密度を落とし、厚いところだけ高く盛り上げる。
    density = smooth(0.58, 1.68, field - 1.4 * t[:, None, None] ** 2)
    density *= smooth(0, 0.18, t[:, None, None])
    light = np.zeros_like(density)
    for i in reversed(range(layers)):
        # 太陽の方角はクライアントの平行光源と共通。上方にある雲が光を遮る。
        for step in range(1, layers - i):
            shift = (-round(step * 0.45 / 0.74), -round(step * 0.5 / 0.74))
            light[i] += np.roll(density[i + step], shift, axis=(0, 1))
    return density, np.exp(-0.32 * light)


def sky(size):
    x, y, z = np.moveaxis(directions(size), -1, 0)
    horizon = np.maximum(y, 0)
    facing = np.clip(0.5 * x + 0.74 * y + 0.45 * z, 0, 1)
    blue = mix(np.array([238, 231, 212]), [39, 95, 146], smooth(0, 0.85, horizon) ** 0.34)
    blue = mix(blue, [255, 231, 187], 0.61 * facing ** 7)
    # 各視線を雲底から順に積算する。実行時はキューブマップを一度読むだけ。
    density, light = cloud_layers()
    # 地平線では海霧に溶け込ませる。雲までの距離を固定すると縦に引き伸ばされる。
    visible = y > 0.07
    depth = 1 / y[visible]
    rays = np.stack((z[visible], x[visible])) * depth
    transmittance = np.ones_like(depth)
    clouds = np.zeros((depth.size, 3), dtype=np.float32)
    shade = np.array([99, 127, 156], dtype=np.float32)
    for i, (layer, sun) in enumerate(zip(density, light)):
        pos = rays * (58 + i)
        opacity = 1 - np.exp(-0.34 * depth * map_coordinates(
            layer, pos, mode="grid-wrap", order=1))
        brightness = map_coordinates(sun, pos, mode="grid-wrap", order=1)
        color = mix(shade, [255, 249, 232], 0.86 * brightness + 0.14 * i / len(light))
        clouds += (transmittance * opacity)[:, None] * color
        transmittance *= 1 - opacity
    lit = clouds + transmittance[:, None] * blue[visible]
    blue[visible] = mix(blue[visible], lit, smooth(0.07, 0.24, y[visible]))
    sky_color = mix(blue, [255, 250, 222], 0.92 * facing ** 42)
    return mix(sky_color, [61, 71, 82], smooth(0.0, -0.34, y)) / 255


def lighting(background):
    """空の拡散反射と粗さ別の鏡面反射をオフラインで積分する。"""
    source = 32
    mirror = 256
    def reduce_sky(side):
        n = background.shape[1] // side
        return background.reshape(6, side, n, side, n, 3).mean(axis=(2, 4))

    rays = directions(source).reshape(-1, 3)
    radiance = reduce_sky(source).reshape(-1, 3)
    # キューブ各画素の立体角の相対値。角の画素ほどカバーする面積が小さい。
    area = np.max(np.abs(rays), axis=1) ** 3

    def integrate(size, specular=False):
        if specular and size > 64:
            return reduce_sky(size)
        normals = directions(size).reshape(-1, 3)
        result = np.empty_like(normals)
        roughness = np.log2(mirror / size) / np.log2(mirror)
        for i in range(0, len(normals), 256):
            nl = np.einsum("ij,kj->ik", normals[i:i+256], rays).clip(0, 1)
            weights = nl * area
            if specular:
                # 視線と法線が一致すると仮定した GGX。半角の余弦の二乗は (1+N·L)/2。
                nh2 = (1 + nl) * 0.5
                weights /= (1 + (roughness ** 4 - 1) * nh2) ** 2
            result[i:i+256] = (np.einsum("ij,jk->ik", weights, radiance)
                               / weights.sum(axis=1, keepdims=True))
        return result.reshape(6, size, size, 3)

    write("irradiance", integrate(16))
    write("reflection", reduce_sky(mirror), prefilter=lambda size: integrate(size, True))


if __name__ == "__main__":
    background = sky(512).astype(np.float32)
    write("sky", background, srgb=True)
    lighting(to_linear(background))
