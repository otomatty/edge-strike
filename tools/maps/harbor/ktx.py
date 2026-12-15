"""港の材質を、Bevy が標準で読める RG8 と RGBA8 の KTX 2.0 にまとめる。"""
from pathlib import Path
import struct

import numpy as np
import zstandard as zstd

OUTPUT = Path(__file__).resolve().parents[3] / "assets/textures/harbor"
MAGIC = b"\xabKTX 20\xbb\r\n\x1a\n"


def descriptor(srgb, stride):
    # Khronos 基本データ形式記述子。RGB だけを sRGB にし、アルファは常に線形。
    block = 24 + 16 * stride
    header = struct.pack("<IIHH4B4xB7x", block + 4, 0, 2, block, 1, 1, 2 if srgb else 1, 0, stride)
    return header + b"".join(
        struct.pack("<HBBIII", i * 8, 7, channel, 0, 0, 255)
        for i, channel in enumerate((0, 1, 2, 31 if srgb else 15)[:stride])
    )


def to_linear(light):
    return np.where(light <= 0.04045, light / 12.92, ((light + 0.055) / 1.055) ** 2.4)


def to_srgb(light):
    return np.where(light <= 0.0031308, 12.92 * light, 1.055 * light ** (1 / 2.4) - 0.055)


def write(name, values, *, srgb=False, normals=False, prefilter=None):
    """浮動小数点の色、法線または材質係数から、1 px までの全ミップ段を作る。"""
    values = np.asarray(values, dtype=np.float32)
    if values.ndim == 3:
        values = values[None]
    faces, height, width, channels = values.shape
    assert faces in (1, 6) and width == height and width & (width - 1) == 0
    assert np.isfinite(values).all() and channels in (2, 3, 4)
    # RG8 では法線の XY、または非金属の遮蔽と粗さだけを保存する。
    stride = 2 if normals or channels == 2 else 4
    assert not (stride == 2 and srgb)
    if normals:
        assert channels == 3 and (values[..., 2] > 0).all()
    if srgb:
        values = values.clip(0, 1)
        values[..., :3] = to_linear(values[..., :3])
    compressor = zstd.ZstdCompressor(level=12)
    levels = []
    size = width
    while True:
        samples = values
        if normals:
            magnitude = np.linalg.norm(values, axis=-1, keepdims=True)
            samples = 0.5 + 0.5 * values / np.maximum(magnitude, 1e-6)
        elif srgb:
            samples = values.copy()
            samples[..., :3] = to_srgb(values[..., :3])
        pixels = np.full((faces, size, size, stride), 255, dtype=np.uint8)
        pixels[..., :channels] = np.rint(samples[..., :stride].clip(0, 1) * 255)
        if normals:
            # Bevy のシェーダーが sqrt(1-x²-y²) を使うので量子化後にも確かめる。
            xy = pixels.astype(np.int32) * 2 - 255
            assert ((xy ** 2).sum(axis=-1) <= 255 ** 2).all()
        levels.append((compressor.compress(pixels), pixels.nbytes))
        if size == 1:
            break
        size //= 2
        if prefilter is None:
            values = values.reshape(faces, size, 2, size, 2, channels).mean(axis=(2, 4))
        else:
            values = prefilter(size)

    # レベル索引は大きい順、Zstandard で独立圧縮した本体は小さい順。
    dfd = descriptor(srgb, stride)
    n = len(levels)
    offset = 80 + 24 * n
    fmt = 16 if stride == 2 else (43 if srgb else 37)
    header = MAGIC + struct.pack("<13I2Q", fmt, 1, width, height, 0,
                                 0, faces, n, 2, offset, len(dfd), 0, 0, 0, 0)
    offset += len(dfd)
    index = []
    for data, size_bytes in reversed(levels):
        index.append(struct.pack("<QQQ", offset, len(data), size_bytes))
        offset += len(data)
    OUTPUT.mkdir(exist_ok=True, parents=True)
    path = OUTPUT / f"{name}.ktx2"
    with path.open("wb") as stream:
        stream.write(header)
        stream.writelines(reversed(index))
        stream.write(dfd)
        stream.writelines(block for block, _ in reversed(levels))
    print(f"{name}  {width} × {height} × {faces}  {offset:,} B", flush=True)
