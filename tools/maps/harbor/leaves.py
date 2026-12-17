"""海上温室用の葉脈。頂点色で種類を塗り分けるため、白を基調に一枚を共用する。"""
import numpy as np

from ktx import write


def veins():
    n = 128
    t = (np.arange(n, dtype=np.float32) + 0.5) / n
    x, y = np.meshgrid(t - 0.5, t)
    d = np.abs(x)
    vein = np.exp(-(x / 0.015) ** 2)
    offset = 8 * (y - 0.67 * d + d * d * 0.5)
    branches = np.exp(-((offset - np.rint(offset)) / 0.091) ** 2)
    filaments = np.sin(103 * offset)
    fold = 0.61 + 0.27 * y + 0.13 * d + 0.053 * np.tanh(25 * x)
    surface = fold + 0.094 * branches + 0.022 * filaments
    return np.stack([surface + 0.47 * vein, surface + 0.14 + 0.18 * vein,
                     surface + 0.04], axis=-1)


if __name__ == "__main__":
    write("leaf_color", veins(), srgb=True)
