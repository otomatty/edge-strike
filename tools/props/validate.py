"""Bevy 用の GLB とマニフェストを標準ライブラリだけで検査する。"""

import argparse
import json
import math
import struct
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path


BOUNDS_TOLERANCE = 0.03
WEAPON_SOCKETS = ("muzzle", "ejection", "sight_rear", "sight_front", "magazine", "grip_support")
UNSUPPORTED_EXTENSIONS = {
    "KHR_draco_mesh_compression",
    "KHR_mesh_quantization",
    "KHR_materials_variants",
    "EXT_meshopt_compression",
}
COMPONENTS = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}
ACCESSOR_TYPES = {
    "SCALAR": (1, 1), "VEC2": (1, 2), "VEC3": (1, 3), "VEC4": (1, 4),
    "MAT2": (2, 2), "MAT3": (3, 3), "MAT4": (4, 4),
}
IDENTITY = (1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def finite(value):
    return type(value) in (int, float) and math.isfinite(value)


def parse_float(value):
    result = float(value)
    require(math.isfinite(result), "JSON に NaN または無限大がある")
    return result


def parse_json(data):
    return json.loads(data, parse_float=parse_float, parse_constant=parse_float)


def vector(value, length):
    require(isinstance(value, list) and len(value) == length and all(map(finite, value)),
            f"有限な {length} 成分の配列が必要")
    return tuple(value)


def item(items, index):
    require(type(index) is int and 0 <= index < len(items), f"参照インデックスが範囲外 ({index})")
    return items[index]


def natural(value, minimum=0):
    require(type(value) is int and value >= minimum, f"{minimum} 以上の整数が必要")
    return value


def read_glb(path):
    data = path.read_bytes()
    require(len(data) >= 20, "GLB ヘッダーが短い")
    magic, version, length = struct.unpack_from("<4sII", data)
    require((magic, version, length) == (b"glTF", 2, len(data)), "GLB ヘッダーが不正")
    json_size, kind = struct.unpack_from("<I4s", data, 12)
    json_end = 20 + json_size
    require(kind == b"JSON" and json_size % 4 == 0 and json_end <= length,
            "先頭の JSON チャンクの種類または長さが不正")
    document = parse_json(data[20:json_end])
    offset = json_end
    binary = None
    while offset < length:
        require(offset + 8 <= length, "チャンクヘッダーが短い")
        size, kind = struct.unpack_from("<I4s", data, offset)
        start = offset + 8
        require(size % 4 == 0 and start + size <= length, "チャンク長が不正")
        require(kind != b"JSON", "JSON チャンクは先頭に一つ必要")
        if kind == b"BIN\x00":
            require(offset == json_end, "BIN チャンクの順序または個数が不正")
            binary = memoryview(data)[start:start + size]
        offset = start + size
    require(document["asset"]["version"] == "2.0", "glTF 2.0 が必要")
    require(document.get("extensionsRequired", []) == [], "必須拡張がある")
    unsupported = UNSUPPORTED_EXTENSIONS.intersection(document.get("extensionsUsed", []))
    require(not unsupported, f"未対応の拡張 ({', '.join(sorted(unsupported))})")

    buffers = document.get("buffers", [])
    require(len(buffers) == 1 and binary is not None and "uri" not in buffers[0],
            "GLB 内に一つのバッファが必要")
    size = natural(buffers[0]["byteLength"], 1)
    require(0 <= len(binary) - size <= 3, "バッファ長が BIN チャンクと一致しない")
    return document, binary[:size]


class Accessors:
    def __init__(self, document, binary):
        self.entries = document.get("accessors", [])
        self.views = []
        for view in document.get("bufferViews", []):
            start = natural(view.get("byteOffset", 0))
            end = start + natural(view["byteLength"], 1)
            stride = view.get("byteStride")
            require(view["buffer"] == 0 and end <= len(binary), "bufferView がバッファ範囲外")
            if stride is not None:
                require(type(stride) is int and 4 <= stride <= 252 and stride % 4 == 0,
                        "byteStride が不正")
            self.views.append((binary[start:end], start, stride))
        self.values = [self.decode(entry) for entry in self.entries]

    def read(self, view_index, offset, count, component, layout, packed=False):
        view, start, stride = item(self.views, view_index)
        offset = natural(offset)
        code = COMPONENTS[component]
        width = struct.calcsize(code)
        columns, rows = ACCESSOR_TYPES[layout]
        column_size = width * rows
        column_stride = (column_size + 3) & ~3 if columns > 1 else column_size
        element_size = columns * column_stride
        require(not packed or stride is None, "密な配列に byteStride が指定されている")
        stride = stride or element_size
        data_size = (columns - 1) * column_stride + column_size
        require(offset % width == 0 and (start + offset) % width == 0
                and stride >= element_size and stride % width == 0
                and offset + (count - 1) * stride + data_size <= len(view),
                "アクセサーの位置または長さが範囲外")
        column_format = struct.Struct("<" + code * rows)
        values = [
            tuple(value for column in range(columns)
                  for value in column_format.unpack_from(view, base + column * column_stride))
            for base in range(offset, offset + count * stride, stride)
        ]
        require(component != 5126 or all(math.isfinite(x) for row in values for x in row),
                "アクセサーに NaN または無限大がある")
        return values

    def decode(self, entry):
        count = natural(entry["count"], 1)
        component, layout = entry["componentType"], entry["type"]
        columns, rows = ACCESSOR_TYPES[layout]
        require(component in COMPONENTS, "アクセサーの componentType が不正")
        sparse = entry.get("sparse")
        if "bufferView" in entry:
            values = self.read(entry["bufferView"], entry.get("byteOffset", 0), count, component, layout)
        else:
            require(entry.get("byteOffset", 0) == 0, "bufferView のないアクセサーに byteOffset がある")
            values = None
        if sparse is not None:
            length = natural(sparse["count"], 1)
            require(length <= count, "sparse の要素数が範囲外")
            source = sparse["indices"]
            index_type = source["componentType"]
            require(index_type in (5121, 5123, 5125), "sparse のインデックス型が不正")
            indices = self.read(source["bufferView"], source.get("byteOffset", 0),
                                length, index_type, "SCALAR", packed=True)
            source = sparse["values"]
            replacements = self.read(source["bufferView"], source.get("byteOffset", 0),
                                     length, component, layout, packed=True)
            previous = -1
            for (index,), value in zip(indices, replacements):
                require(previous < index < count, "sparse のインデックスが範囲外または昇順でない")
                if values is not None:
                    values[index] = value
                previous = index
            if values is None:
                values = ZeroAccessor(count, columns * rows, dict(zip((i[0] for i in indices), replacements)))
        if values is None:
            values = ZeroAccessor(count, columns * rows, {})
        return values

    def get(self, index, layout, components):
        entry = item(self.entries, index)
        require(entry["type"] == layout and entry["componentType"] in components
                and not entry.get("normalized", False), "アクセサーの型が不正")
        return self.values[index]


class ZeroAccessor:
    """バッファを持たないアクセサーの未指定値を必要な時にゼロとして読む。"""

    def __init__(self, count, width, replacements):
        self.count = count
        self.zero = (0,) * width
        self.replacements = replacements

    def __len__(self):
        return self.count

    def __getitem__(self, index):
        if not 0 <= index < self.count:
            raise IndexError(index)
        return self.replacements.get(index, self.zero)


def subtract(a, b):
    return tuple(x - y for x, y in zip(a, b))


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def cross(a, b):
    x, y, z = a
    u, v, w = b
    return (y * w - z * v, z * u - x * w, x * v - y * u)


def bounds(points):
    low = [math.inf] * 3
    high = [-math.inf] * 3
    for point in points:
        require(all(map(finite, point)), "座標に NaN または無限大がある")
        for axis, value in enumerate(point):
            low[axis] = min(low[axis], value)
            high[axis] = max(high[axis], value)
    require(math.isfinite(low[0]), "頂点がない")
    return tuple(low), tuple(high)


def node_matrix(node):
    if "matrix" in node:
        require(not {"translation", "rotation", "scale"}.intersection(node), "行列と TRS の併用")
        matrix = vector(node["matrix"], 16)
        require(matrix[3::4] == (0, 0, 0, 1), "ノードの行列がアフィン変換でない")
        return matrix
    tx, ty, tz = vector(node.get("translation", [0, 0, 0]), 3)
    x, y, z, w = vector(node.get("rotation", [0, 0, 0, 1]), 4)
    sx, sy, sz = vector(node.get("scale", [1, 1, 1]), 3)
    require(abs(math.hypot(x, y, z, w) - 1) <= 1e-5, "回転クォータニオンの長さが不正")
    return (
        sx * (1 - 2 * (y*y + z*z)), sx * 2 * (x*y + z*w), sx * 2 * (x*z - y*w), 0,
        sy * 2 * (x*y - z*w), sy * (1 - 2 * (x*x + z*z)), sy * 2 * (y*z + x*w), 0,
        sz * 2 * (x*z + y*w), sz * 2 * (y*z - x*w), sz * (1 - 2 * (x*x + y*y)), 0,
        tx, ty, tz, 1,
    )


def compose(a, b):
    return tuple(
        sum(a[k * 4 + row] * b[column * 4 + k] for k in range(4))
        for column in range(4) for row in range(4)
    )


def transform(matrix, point):
    return tuple(dot(matrix[axis::4], (*point, 1)) for axis in range(3))


@dataclass
class Geometry:
    points: list
    triangles: int
    degenerate: int
    materials: set
    volume: float


def inspect_mesh(mesh, accessors, materials, check_primitives=False):
    result = Geometry([], 0, 0, set(), 0.0)
    for primitive in mesh["primitives"]:
        require(primitive.get("mode", 4) == 4, "プリミティブが TRIANGLES ではない")
        attributes = primitive["attributes"]
        require("NORMAL" in attributes, "NORMAL がない")
        pos_index = attributes["POSITION"]
        positions = accessors.get(pos_index, "VEC3", (5126,))
        normals = accessors.get(attributes["NORMAL"], "VEC3", (5126,))
        actual = bounds(positions)
        pos_entry = accessors.entries[pos_index]
        for key, endpoint in zip(("min", "max"), actual):
            declared = vector(pos_entry[key], 3)
            require(all(math.isclose(a, b, rel_tol=1e-7, abs_tol=1e-7)
                        for a, b in zip(declared, endpoint)), f"POSITION の {key} が実データと違う")
        for index in attributes.values():
            require(len(item(accessors.values, index)) == len(positions), "頂点属性の要素数が違う")
        require(all(abs(math.hypot(*normal) - 1) <= 0.01 for normal in normals),
                "頂点法線の長さが 1 ± 0.01 の範囲外")
        if "indices" in primitive:
            index = primitive["indices"]
            indices = accessors.get(index, "SCALAR", (5121, 5123, 5125))
            require(all(value < len(positions) for (value,) in indices), "頂点インデックスが範囲外")
            vertex_ids = [value for (value,) in indices]
        else:
            vertex_ids = range(len(positions))
        require(len(vertex_ids) > 0 and len(vertex_ids) % 3 == 0, "三角形の頂点数が不正")
        if "material" in primitive:
            material = primitive["material"]
            item(materials, material)
            result.materials.add(material)
        result.points.extend(positions)
        result.triangles += len(vertex_ids) // 3
        volume = 0.0
        for i, j, k in zip(vertex_ids[::3], vertex_ids[1::3], vertex_ids[2::3]):
            a, b, c = positions[i], positions[j], positions[k]
            normal = cross(subtract(b, a), subtract(c, a))
            if math.hypot(*normal) <= 1e-10:
                result.degenerate += 1
                continue
            mean_normal = tuple(sum(axis) / 3 for axis in zip(normals[i], normals[j], normals[k]))
            require(dot(normal, mean_normal) > 0, "巻き順と頂点法線が逆向き")
            volume += dot(a, normal) / 6
        if check_primitives:
            require(volume > 0, "プリミティブの符号付き体積が正でない")
        result.volume += volume
    require(result.volume > 0, "メッシュの符号付き体積が正でない")
    return result


@dataclass
class GlbStats:
    low: tuple
    high: tuple
    triangles: int
    materials: int
    degenerate: int

    @property
    def size(self):
        return subtract(self.high, self.low)


def inspect_glb(path, *, weapons=False, glb=None):
    document, binary = glb if glb is not None else read_glb(path)
    accessors = Accessors(document, binary)
    materials = document.get("materials", [])
    meshes = [inspect_mesh(mesh, accessors, materials, check_primitives=weapons)
              for mesh in document.get("meshes", [])]
    nodes = document.get("nodes", [])

    @lru_cache(maxsize=None)
    def local_matrix(index):
        return node_matrix(item(nodes, index))

    def instances(index, parent, ancestors):
        node = item(nodes, index)
        require(index not in ancestors, "ノード階層が循環している")
        matrix = compose(parent, local_matrix(index))
        if "mesh" in node:
            mesh = item(meshes, node["mesh"])
            determinant = dot(matrix[:3], cross(matrix[4:7], matrix[8:11]))
            require(finite(determinant) and mesh.volume * determinant > 0,
                    "ノード変換後の符号付き体積が正でない")
            yield mesh, matrix
        for child in node.get("children", []):
            yield from instances(child, matrix, ancestors | {index})

    scenes = document["scenes"]
    scene = item(scenes, 0)
    if "scene" in document:
        item(scenes, document["scene"])
    placed = [pair for root in scene.get("nodes", []) for pair in instances(root, IDENTITY, set())]
    low, high = bounds(transform(matrix, point) for mesh, matrix in placed for point in mesh.points)
    used = set().union(*(mesh.materials for mesh, _ in placed))
    require(len(used) == len(materials), "Scene(0) に未使用のマテリアルがある")
    return GlbStats(low, high, sum(mesh.triangles for mesh, _ in placed),
                    len(materials), sum(mesh.degenerate for mesh, _ in placed))


def lod_limits(level, triangles, materials, lod0_triangles, previous_triangles, budget):
    maximum = budget["max_triangles"][level]
    if triangles > maximum:
        yield f"三角形数が上限 {maximum} を超える"
    if materials > budget["max_materials"]:
        yield f"マテリアル数が上限 {budget['max_materials']} を超える"
    if level == 1 and lod0_triangles is not None:
        ratio = budget.get("lod1_max_ratio")
        if ratio is not None and lod0_triangles >= budget.get("lod1_ratio_exempt_below", 0):
            if triangles > lod0_triangles * ratio:
                yield f"三角形数が LOD0 の {ratio:.0%} を超える"
    if previous_triangles is not None:
        if triangles > previous_triangles or (level == 1 and triangles == previous_triangles):
            yield "三角形数が前の LOD から減っていない"


def collider_bounds(colliders):
    def corners():
        require(isinstance(colliders, list) and colliders, "colliders が空または不正")
        for collider in colliders:
            shape = collider["shape"]
            if shape == "convex_hull":
                points = [vector(point, 3) for point in collider["points"]]
                require(len(points) >= 4 and len(set(points)) == len(points),
                        "凸包には異なる 4 点以上が必要")
                offsets = [subtract(point, points[0]) for point in points[1:]]
                edge = max(offsets, key=lambda v: math.hypot(*v))
                normal = max((cross(edge, v) for v in offsets), key=lambda v: math.hypot(*v))
                require(any(abs(dot(normal, v)) > 1e-12 for v in offsets), "凸包に体積がない")
                yield from points
                continue
            center = vector(collider["center"], 3)
            if shape == "box":
                x, y, z = vector(collider["half_extents"], 3)
                angle = collider["rotation_y"]
                require(min(x, y, z) > 0 and finite(angle), "箱の半寸法または回転角が不正")
                c, s = abs(math.cos(angle)), abs(math.sin(angle))
                half = (c * x + s * z, y, s * x + c * z)
            elif shape == "cylinder":
                radius, height = collider["radius"], collider["half_height"]
                require(finite(radius) and radius > 0 and finite(height) and height > 0,
                        "円柱の半径または半高が不正")
                half = (radius, height, radius)
            else:
                raise ValueError(f"不明な collider の形状 ({shape})")
            yield subtract(center, half)
            yield tuple(c + h for c, h in zip(center, half))

    return bounds(corners())


def near(a, b, tolerance=BOUNDS_TOLERANCE):
    return all(abs(x - y) <= tolerance for x, y in zip(a, b))


def check_weapon_nodes(document, root_name, definition, min_z):
    nodes = document["nodes"]
    scene = item(document["scenes"], 0)
    (root_index,) = scene["nodes"]
    root = item(nodes, root_index)
    require(root["name"] == root_name and "mesh" in root and node_matrix(root) == IDENTITY,
            "本体ノードの名前、メッシュ、または原点が不正")
    children = {item(nodes, index)["name"]: item(nodes, index) for index in root.get("children", [])}
    require(len(children) == len(root.get("children", [])), "本体の子ノード名が重複している")
    moving = definition["nodes"]
    require(moving[0] == root_name.rsplit("_lod", 1)[0] + "_lod0" and "magazine" in moving[1:],
            "マニフェストの本体または magazine ノード名が不正")
    require(all("mesh" in children[name] for name in moving[1:]),
            "可動部が本体の子のメッシュになっていない")

    expected = definition["sockets"]
    positions = {}
    for name in WEAPON_SOCKETS:
        entry = expected[name]
        target = vector(entry["position"] if name == "ejection" else entry, 3)
        node = children["socket_" + name]
        matrix = node_matrix(node)
        position = matrix[12:15]
        require(not {"mesh", "camera", "skin"}.intersection(node)
                and matrix[:12] == IDENTITY[:12] and not node.get("children"),
                f"socket_{name} が単位回転の空ノードでない")
        require(math.dist(position, target) <= 0.001,
                f"socket_{name} の位置がマニフェストと 1 mm より離れている")
        positions[name] = position

    muzzle = positions["muzzle"]
    require(muzzle[2] < 0 and abs(muzzle[0]) < 0.001 and abs(muzzle[2] - min_z) <= 0.005,
            "socket_muzzle がメッシュの銃口端にない")

    visited = set()

    def check_depth(index, parent):
        require(index not in visited, "循環または複数の親を持つノードがある")
        visited.add(index)
        node = item(nodes, index)
        matrix = compose(parent, node_matrix(node))
        require(matrix[14] >= muzzle[2] - 1e-7, "socket_muzzle より銃口側にノードがある")
        for child in node.get("children", []):
            check_depth(child, matrix)

    check_depth(root_index, IDENTITY)
    require(len(visited) == len(nodes), "本体の階層外にノードがある")
    require(math.dist(node_matrix(children["magazine"])[12:15], positions["magazine"]) <= 0.001,
            "magazine の原点が差し込み口にない")
    rear, front = positions["sight_rear"], positions["sight_front"]
    require(abs(rear[0] - front[0]) <= 0.001 and abs(rear[1] - front[1]) <= 0.003
            and front[2] < rear[2], "前後の照準ソケットの位置関係が不正")
    direction = vector(expected["ejection"]["direction"], 3)
    require(positions["ejection"][0] > 0 and direction[0] > direction[1] > 0
            and abs(math.hypot(*direction) - 1) <= 0.001, "排莢口の位置または方向が不正")
    require(not document.get("textures"), "武器にテクスチャがある")


def validate_lod(stats, lod, definition, category, name, reference, previous, budget):
    level = lod["level"]
    expected_size = vector(definition["size"], 3)
    require(min(expected_size) > 0, "size の各成分は正である必要がある")
    if category == "props" and not near(stats.size, expected_size):
        yield f"寸法が size と 3 cm 以上違う ({stats.size})"
    if category == "props":
        if abs(stats.low[1]) > 0.01 or any(abs(stats.low[i] + stats.high[i]) > 0.04 for i in (0, 2)):
            yield "原点が底面中央の許容範囲外"
    else:
        declared = definition["bounds"]
        if not (near(stats.low, vector(declared["min"], 3), 0.002)
                and near(stats.high, vector(declared["max"], 3), 0.002)):
            yield "境界がマニフェストと 2 mm より離れている"
        if not near(stats.size, expected_size, 0.004):
            yield "寸法が size と 4 mm より違う"
        if math.hypot(*(max(low, -high, 0) for low, high in zip(stats.low, stats.high))) > 0.05:
            yield "原点が境界から 5 cm より離れている"
        if abs((stats.low[0] + stats.high[0]) / 2) > 0.015:
            yield "X 方向の中心が原点から 1.5 cm より離れている"
    if stats.triangles != natural(lod["triangles"], 1):
        yield "三角形数がマニフェストと違う"
    if stats.materials != natural(lod["materials"]):
        yield "マテリアル数がマニフェストと違う"
    if stats.degenerate > stats.triangles * 0.01:
        yield "縮退三角形が 1% を超える"
    yield from lod_limits(level, stats.triangles, stats.materials,
                          reference.triangles if reference else None,
                          previous.triangles if previous else None, budget)
    tolerance = 0.01 if category == "weapons" else BOUNDS_TOLERANCE
    if level > 0 and reference is not None and not (
        near(stats.low, reference.low, tolerance) and near(stats.high, reference.high, tolerance)
    ):
        yield f"境界が LOD0 と {tolerance * 100:g} cm より違う"
    if level == 0 and category == "props":
        low, high = collider_bounds(definition["colliders"])
        enclosed = all(low[i] <= stats.low[i] + 1e-4 and high[i] >= stats.high[i] - 1e-4
                       for i in range(3))
        if not (near(low, stats.low) and near(high, stats.high)) and not (
            category == "props" and name == "sandbag_wall" and enclosed
        ):
            yield "collider の境界が LOD0 と 3 cm 以上違う"


INPUT_ERRORS = (OSError, ValueError, KeyError, TypeError, IndexError, OverflowError,
                AttributeError, RecursionError, struct.error)


def validate_manifest(path, budgets_path):
    manifest = parse_json(path.read_bytes())
    budgets = parse_json(budgets_path.read_bytes())
    categories = {"props", "weapons"}.intersection(manifest)
    require(len(categories) == 1, "props または weapons の区分を一つ指定する")
    category = categories.pop()
    budget = budgets[category]
    assets = manifest[category]
    require(isinstance(assets, dict) and assets, "検査対象がない")
    results = []
    for name, definition in assets.items():
        lods = definition["lods"]
        require([lod["level"] for lod in lods] == list(range(len(budget["max_triangles"]))),
                f"{name} の LOD レベルまたは個数が不正")
        reference = previous = None
        for lod in lods:
            file = lod["file"]
            stats = None
            errors = []
            try:
                asset_path = path.parent / file
                if category == "weapons":
                    glb = read_glb(asset_path)
                    stats = inspect_glb(asset_path, weapons=True, glb=glb)
                    check_weapon_nodes(glb[0], f"{name}_lod{lod['level']}", definition, stats.low[2])
                else:
                    stats = inspect_glb(asset_path)
                errors.extend(validate_lod(stats, lod, definition, category, name, reference, previous, budget))
            except INPUT_ERRORS as error:
                errors.append(str(error))
            if lod["level"] == 0:
                reference = stats
            previous = stats
            results.append({
                "file": file, "status": "NG" if errors else "OK",
                "triangles": stats.triangles if stats else None,
                "materials": stats.materials if stats else None,
                "degenerate": stats.degenerate if stats else None,
                "errors": errors,
            })
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--budgets", type=Path, required=True)
    parser.add_argument("--json", type=Path, dest="json_path")
    args = parser.parse_args()
    try:
        results = validate_manifest(args.manifest, args.budgets)
    except INPUT_ERRORS as error:
        results = [{"file": str(args.manifest), "status": "NG", "errors": [str(error)]}]

    print("状態  ファイル                           結果")
    for row in results:
        details = row["errors"].copy()
        if row.get("triangles") is not None:
            details.append(f"三角形 {row['triangles']}, 材質 {row['materials']}, 縮退 {row['degenerate']}")
        print(f"{row['status']:4}  {row['file']:32}  {', '.join(details)}")
    if args.json_path:
        try:
            args.json_path.write_text(json.dumps(results, ensure_ascii=False, indent=2) + "\n",
                                      encoding="utf-8")
        except OSError as error:
            parser.exit(1, f"JSON の出力に失敗 ({error})\n")
    return int(any(row["status"] == "NG" for row in results))


if __name__ == "__main__":
    raise SystemExit(main())
