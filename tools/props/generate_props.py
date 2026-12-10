"""マップ用の小物をコードで生成し、GLB とプレビュー画像を書き出す。

使い方:
    python3 tools/props/generate_props.py --out assets/props --preview-dir assets/props/preview

必要なもの: pip install bpy（Blender の Python モジュール。Blender 本体の画面は不要）
寸法の単位はメートル。各小物の原点は「底面の中心」に置く。
"""
import argparse
import json
import math
import random
from pathlib import Path

import bpy  # bmesh と mathutils は bpy の後に読み込む必要がある

import bmesh  # noqa: E402
from mathutils import Euler, Matrix, Vector  # noqa: E402

from validate import inspect_glb, lod_limits

COORDINATE_SYSTEM = "right-handed, +Y up, -Z forward (Bevy / glTF)"
BARRIER_PROFILE = (
    (-0.30, 0.0), (0.30, 0.0), (0.30, 0.08), (0.16, 0.33),
    (0.09, 0.80), (-0.09, 0.80), (-0.16, 0.33), (-0.30, 0.08),
)
WALL_BODY = (
    ((3.0, 0.22, 2.4), (0, 0, 1.2), "concrete"),
    ((3.0, 0.34, 0.30), (0, 0, 0.15), "concrete_dark"),
    ((3.0, 0.30, 0.08), (0, 0, 2.44), "concrete_dark"),
)
WALL_POSTS = tuple(
    ((0.36, 0.36, 2.5), (x, 0, 1.25), "concrete_dark") for x in (-1.5, 1.5)
)

# 名前: (色 RGB, ざらつき, 金属度)
MATERIALS = {
    "wood_panel": ((0.50, 0.34, 0.18), 0.85, 0.0),
    "wood_frame": ((0.30, 0.19, 0.10), 0.80, 0.0),
    "concrete": ((0.42, 0.41, 0.39), 0.92, 0.0),
    "concrete_dark": ((0.26, 0.25, 0.24), 0.95, 0.0),
    "metal_teal": ((0.06, 0.28, 0.32), 0.50, 0.6),
    "metal_dark": ((0.10, 0.10, 0.11), 0.45, 0.9),
    "container_red": ((0.42, 0.07, 0.04), 0.60, 0.2),
    "burlap": ((0.55, 0.47, 0.33), 1.00, 0.0),
    "ground": ((0.30, 0.29, 0.27), 1.00, 0.0),
}

_material_cache = {}


def get_material(name):
    if name in _material_cache:
        return _material_cache[name]
    color, roughness, metallic = MATERIALS[name]
    mat = bpy.data.materials.new(name)
    try:
        mat.use_nodes = True
    except Exception:
        pass
    nodes = mat.node_tree.nodes
    bsdf = next((n for n in nodes if n.type == "BSDF_PRINCIPLED"), None)
    if bsdf is None:
        bsdf = nodes.new("ShaderNodeBsdfPrincipled")
        out = next((n for n in nodes if n.type == "OUTPUT_MATERIAL"), None)
        if out is None:
            out = nodes.new("ShaderNodeOutputMaterial")
        mat.node_tree.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])
    bsdf.inputs["Base Color"].default_value = (*color, 1.0)
    bsdf.inputs["Roughness"].default_value = roughness
    bsdf.inputs["Metallic"].default_value = metallic
    _material_cache[name] = mat
    return mat


class Builder:
    """箱・円柱・押し出し形状を 1 つのメッシュに積み上げる。"""

    def __init__(self, name):
        self.name = name
        self.bm = bmesh.new()
        self.mats = []

    def _mat_index(self, name):
        if name not in self.mats:
            self.mats.append(name)
        return self.mats.index(name)

    def _tag(self, verts, mat, smooth):
        index = self._mat_index(mat)
        faces = {f for v in verts for f in v.link_faces}
        for face in faces:
            face.material_index = index
            face.smooth = smooth
        return faces

    def box(self, size, loc, mat, rot=(0.0, 0.0, 0.0), smooth=False):
        matrix = (
            Matrix.Translation(loc)
            @ Euler(rot).to_matrix().to_4x4()
            @ Matrix.Diagonal((*size, 1.0))
        )
        result = bmesh.ops.create_cube(self.bm, size=1.0, matrix=matrix)
        self._tag(result["verts"], mat, smooth)

    def cylinder(self, radius, depth, loc, mat, segments=24, rot=(0.0, 0.0, 0.0)):
        matrix = Matrix.Translation(loc) @ Euler(rot).to_matrix().to_4x4()
        result = bmesh.ops.create_cone(
            self.bm,
            cap_ends=True,
            cap_tris=False,
            segments=segments,
            radius1=radius,
            radius2=radius,
            depth=depth,
            matrix=matrix,
        )
        for face in self._tag(result["verts"], mat, True):
            if len(face.verts) > 4:
                face.smooth = False

    def prism_x(self, profile_yz, length, mat):
        """(y, z) の断面を X 方向に押し出す。"""
        half = length / 2.0
        front = [self.bm.verts.new((-half, y, z)) for y, z in profile_yz]
        back = [self.bm.verts.new((half, y, z)) for y, z in profile_yz]
        faces = [self.bm.faces.new(front), self.bm.faces.new(list(reversed(back)))]
        count = len(profile_yz)
        for i in range(count):
            j = (i + 1) % count
            faces.append(self.bm.faces.new((front[i], back[i], back[j], front[j])))
        bmesh.ops.recalc_face_normals(self.bm, faces=faces)
        index = self._mat_index(mat)
        for face in faces:
            face.material_index = index
            face.smooth = False

    def finish(self, bevel=None, bevel_segments=1):
        mesh = bpy.data.meshes.new(self.name)
        self.bm.normal_update()
        self.bm.to_mesh(mesh)
        self.bm.free()
        for name in self.mats:
            mesh.materials.append(get_material(name))
        obj = bpy.data.objects.new(self.name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        if bevel:
            mod = obj.modifiers.new("Bevel", "BEVEL")
            mod.width = bevel
            mod.segments = bevel_segments
            mod.limit_method = "ANGLE"
        return obj


def make_crate(level):
    """木箱 1.0 x 1.0 x 1.0 m"""
    b = Builder("crate_wood")
    if level == 2:
        b.box((1, 1, 0.82), (0, 0, 0.50), "wood_panel")
        for z in (0.045, 0.955):
            b.box((1, 1, 0.09), (0, 0, z), "wood_frame")
        return b.finish()
    b.box((0.92, 0.92, 0.92), (0, 0, 0.5), "wood_panel")
    # 角で面が重ならないよう、X 方向の梁だけを全長にして残りは間に収める
    t, e = 0.09, 0.455
    inner = 1.0 - 2 * t
    for s1 in (-e, e):
        for s2 in (-e, e):
            b.box((1.0, t, t), (0, s1, 0.5 + s2), "wood_frame")
            b.box((t, inner, t), (s1, 0, 0.5 + s2), "wood_frame")
            b.box((t, t, inner), (s1, s2, 0.5), "wood_frame")
    if level == 1:
        return b.finish()
    q = math.pi / 4
    b.box((1.16, 0.025, 0.09), (0, 0.4725, 0.5), "wood_frame", rot=(0, q, 0))
    b.box((1.16, 0.025, 0.09), (0, -0.4725, 0.5), "wood_frame", rot=(0, -q, 0))
    b.box((0.025, 1.16, 0.09), (0.4725, 0, 0.5), "wood_frame", rot=(q, 0, 0))
    b.box((0.025, 1.16, 0.09), (-0.4725, 0, 0.5), "wood_frame", rot=(-q, 0, 0))
    return b.finish(bevel=0.006)


def make_barrier(level):
    """コンクリート遮蔽物 2.0 x 0.6 x 0.8 m（しゃがむと隠れられる高さ）"""
    b = Builder("barrier_concrete")
    profile = BARRIER_PROFILE
    if level == 2:
        profile = tuple(point for i, point in enumerate(profile) if i not in (2, 7))
    b.prism_x(profile, 2.0, "concrete")
    return b.finish(bevel=0.012 if level == 0 else None)


def make_drum(level):
    """ドラム缶 直径 0.59 x 高さ 0.88 m"""
    b = Builder("drum_metal")
    if level == 2:
        b.cylinder(0.297, 0.89, (0, 0, 0.445), "metal_teal", segments=8)
        return b.finish()
    if level == 1:
        b.cylinder(0.285, 0.86, (0, 0, 0.44), "metal_teal", segments=12)
        for z in (0.015, 0.875):
            b.cylinder(0.297, 0.03, (0, 0, z), "metal_teal", segments=12)
        return b.finish()
    b.cylinder(0.285, 0.86, (0, 0, 0.44), "metal_teal")
    for z in (0.015, 0.865):
        b.cylinder(0.297, 0.03, (0, 0, z), "metal_teal")
    for z in (0.30, 0.58):
        b.cylinder(0.293, 0.025, (0, 0, z), "metal_teal")
    b.cylinder(0.03, 0.02, (0.17, 0, 0.89), "metal_dark", segments=10)
    return b.finish()


def make_sandbags(level):
    """土のうの壁 約 2.5 x 0.35 x 0.8 m"""
    rng = random.Random(7)
    b = Builder("sandbag_wall")
    for row in range(5):
        xs = (-0.93, -0.31, 0.31, 0.93) if row % 2 == 0 else (-0.62, 0.0, 0.62)
        for x in xs:
            b.box(
                (0.60, 0.30, 0.16),
                (x + rng.uniform(-0.015, 0.015), rng.uniform(-0.02, 0.02), 0.08 + 0.155 * row),
                "burlap",
                rot=(0, 0, math.radians(rng.uniform(-4, 4))),
                smooth=level < 2,
            )
    return b.finish(bevel=0.055 if level < 2 else None, bevel_segments=3 if level == 0 else 1)


def make_wall(level):
    """コンクリート壁 3.4 x 0.36 x 2.5 m（立ったまま隠れられる高さ）"""
    b = Builder("wall_concrete")
    if level == 2:
        b.box((3.0, 0.22, 2.48), (0, 0, 1.24), "concrete")
        b.box(*WALL_BODY[1])
    else:
        for part in WALL_BODY:
            b.box(*part)
    for part in WALL_POSTS:
        b.box(*part)
    return b.finish(bevel=0.012 if level == 0 else None)


def make_container(level):
    """輸送コンテナ 6.06 x 2.44 x 2.59 m"""
    b = Builder("container_steel")
    red, dark = "container_red", "metal_dark"
    if level == 2:
        b.box((6.10, 2.46, 2.45), (0.01, 0, 1.365), red)
        b.box((6.10, 2.46, 0.14), (0.01, 0, 0.07), dark)
        return b.finish()
    b.box((5.96, 2.34, 2.43), (0, 0, 1.335), red)
    for y in (-1.17, 1.17):
        b.box((6.06, 0.10, 0.14), (0, y, 0.07), red)
        b.box((6.06, 0.10, 0.10), (0, y, 2.54), red)
    for x in (-2.98, 2.98):
        b.box((0.10, 2.44, 0.14), (x, 0, 0.07), red)
        b.box((0.10, 2.44, 0.10), (x, 0, 2.54), red)
        for y in (-1.16, 1.16):
            b.box((0.12, 0.12, 2.59), (x - math.copysign(0.01, x), y, 1.295), red)
            if level == 1:
                continue
            for z in (0.06, 2.53):
                b.box((0.18, 0.17, 0.125), (x - math.copysign(0.03, x), math.copysign(1.145, y), z), dark)
    for i in range(0, 28, 4 if level == 1 else 1):
        x = -2.7 + 0.2 * i
        for y in (-1.185, 1.185):
            b.box((0.09, 0.035, 2.3), (x, y, 1.335), red)
    for i in range(0, 10, 3 if level == 1 else 1):
        b.box((0.035, 0.09, 2.3), (-2.995, -0.9 + 0.2 * i, 1.335), red)
    if level == 1:
        b.box((0.03, 0.25, 0.04), (3.045, 0, 1.05), dark)
        return b.finish()
    for y in (-0.57, 0.57):
        b.box((0.04, 1.10, 2.30), (2.99, y, 1.335), red)
        b.box((0.03, 0.25, 0.04), (3.045, y, 1.05), dark)
    for y in (-0.85, -0.25, 0.25, 0.85):
        b.cylinder(0.02, 2.3, (3.03, y, 1.335), dark, segments=8)
    return b.finish()


def export_glb(objects, path):
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objects:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = objects[0]
    bpy.ops.export_scene.gltf(
        filepath=str(path),
        export_format="GLB",
        use_selection=True,
        export_apply=True,
    )


def place(obj, x, y, rot_deg=0.0, z=0.0, scale=1.0):
    obj.location = (x, y, z)
    obj.rotation_euler = (0, 0, math.radians(rot_deg))
    obj.scale = (scale, scale, scale)


def instance(obj, name):
    copy = obj.copy()
    copy.name = name
    bpy.context.scene.collection.objects.link(copy)
    return copy


def arrange(props):
    """確認用に小物を並べる。戻り値は追加した複製。"""
    place(props["container_steel"], 1.5, 4.2, 0)
    place(props["wall_concrete"], -5.2, 1.6, 20)
    place(props["sandbag_wall"], -2.9, -1.2, -8)
    place(props["barrier_concrete"], 0.4, -2.2, 6)
    place(props["crate_wood"], 2.8, -1.0, 12)
    place(props["drum_metal"], 4.7, -2.2, 0)
    extras = []
    crate2 = instance(props["crate_wood"], "crate_wood_small")
    place(crate2, 3.75, -0.35, -20, scale=0.6)
    extras.append(crate2)
    drum2 = instance(props["drum_metal"], "drum_metal_b")
    place(drum2, 5.35, -1.75, 40)
    extras.append(drum2)
    return extras


def setup_preview():
    scene = bpy.context.scene
    ground = Builder("_ground")
    ground.box((80, 80, 0.1), (0, 0, -0.05), "ground")
    ground.finish()

    sun_data = bpy.data.lights.new("_sun", "SUN")
    sun_data.energy = 2.8
    sun_data.angle = math.radians(2.0)
    sun = bpy.data.objects.new("_sun", sun_data)
    sun.rotation_euler = (math.radians(52), 0, math.radians(-38))
    scene.collection.objects.link(sun)

    world = bpy.data.worlds.new("_world")
    try:
        world.use_nodes = True
    except Exception:
        pass
    background = next((n for n in world.node_tree.nodes if n.type == "BACKGROUND"), None)
    if background is not None:
        background.inputs["Color"].default_value = (0.55, 0.68, 0.90, 1.0)
        background.inputs["Strength"].default_value = 0.8
    scene.world = world
    try:
        scene.view_settings.view_transform = "Standard"
    except Exception:
        pass

    cam_data = bpy.data.cameras.new("_camera")
    cam_data.lens = 35
    camera = bpy.data.objects.new("_camera", cam_data)
    camera.location = (8.5, -11.5, 5.2)
    target = Vector((0.4, 0.8, 0.9))
    camera.rotation_euler = (target - camera.location).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(camera)
    scene.camera = camera

    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 48
    scene.cycles.use_denoising = True
    scene.cycles.seed = 7
    scene.render.resolution_x = 1280
    scene.render.resolution_y = 720
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    return camera


def render_preview(path):
    bpy.context.scene.render.filepath = str(path.resolve())
    bpy.ops.render.render(write_still=True)


def preview_lods(path, objects, manifest, extras):
    path.mkdir(parents=True, exist_ok=True)
    camera = setup_preview()
    for lods in objects.values():
        for obj in lods[1:]:
            obj.hide_render = True
    render_preview(path / "props_overview.png")
    for obj in extras:
        obj.hide_render = True

    # 行ごとに表示倍率を変え、同じ行の 3 段は同倍率・同角度で比較する。
    pitch = math.radians(32)
    camera.data.type = "ORTHO"
    camera.data.ortho_scale = 16
    camera.location = (0, -20 * math.cos(pitch), 20 * math.sin(pitch))
    camera.rotation_euler = (-camera.location).to_track_quat("-Z", "Y").to_euler()
    yaw = math.radians(17)
    for row, (name, lods) in enumerate(objects.items()):
        width, height, depth = manifest[name]["size"]
        screen_depth = math.sin(yaw) * width + math.cos(yaw) * depth
        screen_height = math.cos(pitch) * height + math.sin(pitch) * screen_depth
        screen_width = math.cos(yaw) * width + math.sin(yaw) * depth
        scale = min(3.9 / screen_width, 1.13 / screen_height)
        row_center = (2.5 - row) * 1.42
        y = (row_center - math.cos(pitch) * height * scale / 2) / math.sin(pitch)
        for level, obj in enumerate(lods):
            place(obj, (level - 1) * 5.05, y, math.degrees(yaw), scale=scale)
            obj.hide_render = False
    render_preview(path / "props_lod_compare.png")


def to_gltf(point):
    x, y, z = point
    return x, z, -y


def box_collider(center, size):
    return {
        "shape": "box", "center": center, "half_extents": [axis / 2 for axis in size],
        "rotation_y": 0.0,
    }


def colliders_for(name, stats):
    center = tuple((low + high) / 2 for low, high in zip(stats.low, stats.high))
    if name == "barrier_concrete":
        # 肩の凹みをまたがないように、断面の 8 点を肩の高さで上下に分ける。
        profiles = (BARRIER_PROFILE[:4] + BARRIER_PROFILE[6:], BARRIER_PROFILE[3:7])
        return [{"shape": "convex_hull", "points": [
            to_gltf((x, y, z)) for x in (-1.0, 1.0) for y, z in profile
        ]} for profile in profiles]
    if name == "drum_metal":
        return [{"shape": "cylinder", "center": center,
                 "radius": max(stats.size[0], stats.size[2]) / 2, "half_height": stats.size[1] / 2}]
    if name == "wall_concrete":
        return [box_collider(to_gltf(loc), (size[0], size[2], size[1]))
                for size, loc, _ in (*WALL_BODY, *WALL_POSTS)]
    if name == "sandbag_wall":
        # 丸めた後も、袋の外端が箱から出ないようにする。
        center = tuple(round(axis, 4) for axis in center)
        size = [2 * math.ceil(max(c - low, high - c) * 10000) / 10000
                for c, low, high in zip(center, stats.low, stats.high)]
        return [box_collider(center, size)]
    return [box_collider(center, stats.size)]


def visibility_range(level, size):
    # 最長辺 2.5 m 以下は基準距離を使い、それより大きければ最長辺に比例させる。
    scale = max(1.0, max(size) / 2.5)
    margins = ((0.0, 0.0), (18 * scale, 22 * scale), (45 * scale, 55 * scale),
               (400 * scale, 420 * scale))
    return {"start_margin": margins[level], "end_margin": margins[level + 1]}


def round_numbers(value):
    if isinstance(value, float):
        return round(value, 4) or 0.0
    if isinstance(value, (tuple, list)):
        return [round_numbers(item) for item in value]
    if isinstance(value, dict):
        return {key: round_numbers(item) for key, item in value.items()}
    return value


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True, help="GLB の出力先フォルダ")
    parser.add_argument("--preview-dir", type=Path, help="プレビュー画像の出力先フォルダ（省略可）")
    args = parser.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)

    bpy.ops.wm.read_factory_settings(use_empty=True)
    makers = [make_crate, make_barrier, make_drum, make_sandbags, make_wall, make_container]
    budget_path = Path(__file__).with_name("budgets.json")
    budget = json.loads(budget_path.read_text(encoding="utf-8"))["props"]
    props, definitions = {}, {}
    for maker in makers:
        objects, lods = [], []
        for level in range(3):
            obj = maker(level)
            if level == 0:
                name = obj.name
            file = f"{name}_lod{level}.glb"
            if level:
                obj.name = f"{name}_lod{level}"
                obj.data.name = obj.name
            export_glb([obj], out / file)
            stats = inspect_glb(out / file)
            if level == 0:
                reference = stats
            problems = list(lod_limits(level, stats.triangles, stats.materials,
                                       reference.triangles, lods[-1]["triangles"] if lods else None,
                                       budget))
            if problems:
                raise ValueError(f"{file} ({', '.join(problems)})")
            objects.append(obj)
            lods.append({"level": level, "file": file, "triangles": stats.triangles,
                         "materials": stats.materials,
                         "visibility_range": visibility_range(level, reference.size)})
        props[name] = objects
        definitions[name] = {"description": maker.__doc__.strip(), "size": reference.size,
                             "lods": lods, "colliders": colliders_for(name, reference)}

    overview = {name: lods[0] for name, lods in props.items()}
    extras = arrange(overview)
    export_glb(list(overview.values()) + extras, out / "props_set.glb")
    manifest = {
        "version": 1, "units": "meters", "coordinate_system": COORDINATE_SYSTEM,
        "origin": "bottom center", "props": definitions,
    }
    (out / "props.json").write_text(
        json.dumps(round_numbers(manifest), ensure_ascii=False, indent=2, allow_nan=False) + "\n",
        encoding="utf-8")
    for name in props:
        (out / f"{name}.glb").unlink(missing_ok=True)
    (out / "props_report.json").unlink(missing_ok=True)
    if args.preview_dir:
        preview_lods(args.preview_dir, props, definitions, extras)


if __name__ == "__main__":
    main()
