"""海霧の上に広がる雲を、6 面で方向を共有するキューブマップにする。"""
import numpy as np
from scipy.ndimage import map_coordinates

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


def sky(size):
    x, y, z = np.moveaxis(directions(size), -1, 0)
    horizon = np.maximum(y, 0)
    # 雲層に視線を投影。遠くほど筋が細くなる。
    u = x / (0.12 + horizon)
    v = z / (0.12 + horizon)
    rng = np.random.default_rng(372)
    cloud = np.zeros_like(x)
    for k in range(7):
        noise = rng.standard_normal((256, 256), dtype=np.float32)
        scale = 1.7 * 2 ** k
        cloud += map_coordinates(noise, [v * scale * 1.5, u * scale],
                                 mode="grid-wrap", order=3) * 0.59 ** k
    facing = np.maximum(0, 0.50 * x + 0.74 * y + 0.45 * z)
    blue = mix(np.array([214, 225, 225]), [57, 108, 135], smooth(0, 0.8, horizon) ** 0.45)
    mist = mix(np.array([225, 228, 222]), [143, 158, 164], smooth(0.14, 2.9, cloud))
    light = mix(blue, mist, smooth(-0.57, 1.16, cloud) * smooth(0.01, 0.16, horizon))
    light = mix(light, [255, 243, 214], 0.8 * facing ** 8)
    return mix(light, [65, 74, 79], smooth(0.0, -0.34, y)) / 255


def lighting():
    """空の拡散反射と粗さ別の鏡面反射をオフラインで積分する。"""
    source = 32
    mirror = 128
    rays = directions(source).reshape(-1, 3)
    radiance = to_linear(sky(source)).reshape(-1, 3).astype(np.float32)
    # キューブ各画素の立体角の相対値。角の画素ほどカバーする面積が小さい。
    area = np.max(np.abs(rays), axis=1) ** 3

    def integrate(size, specular=False):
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
    write("reflection", to_linear(sky(mirror)), prefilter=lambda size: integrate(size, True))


if __name__ == "__main__":
    write("sky", sky(512), srgb=True)
    lighting()
