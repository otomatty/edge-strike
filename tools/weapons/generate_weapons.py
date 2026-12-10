"""架空の武器の GLB、マニフェスト、確認用画像を生成する。"""

import argparse
import itertools
import json
import math
import re
import sys
from pathlib import Path

import bpy
import bmesh
from mathutils import Matrix, Vector

# 小物側のメッシュ組み立てと GLB 検査を共用する。
sys.dont_write_bytecode = True
PROPS_TOOLS = Path(__file__).resolve().parents[1] / "props"
sys.path.insert(0, str(PROPS_TOOLS))
from generate_props import (  # noqa: E402
    COORDINATE_SYSTEM, Builder, export_glb, render_preview, to_gltf,
)
from validate import (  # noqa: E402
    IDENTITY, bounds, check_weapon_nodes, compose, inspect_glb, node_matrix,
    read_glb, require, transform, validate_lod,
)


# 材質名と色は武器側で管理し、小物側の材質表には追加しない。
PALETTE = {
    "alloy": ((0.105, 0.116, 0.128), 0.34, 0.78),
    "polymer": ((0.032, 0.038, 0.044), 0.56, 0.0),
    "dark": ((0.013, 0.017, 0.021), 0.48, 0.57),
    "ember": ((0.74, 0.17, 0.035), 0.35, 0.27),
    "lagoon": ((0.023, 0.43, 0.39), 0.34, 0.24),
    "saffron": ((0.79, 0.55, 0.055), 0.35, 0.25),
}
MATERIALS = {}


def material(name):
    if name not in MATERIALS:
        color, roughness, metallic = PALETTE[name]
        mat = bpy.data.materials.new(name)
        shader = next(node for node in mat.node_tree.nodes if node.type == "BSDF_PRINCIPLED")
        shader.inputs["Base Color"].default_value = (*color, 1.0)
        shader.inputs["Roughness"].default_value = roughness
        shader.inputs["Metallic"].default_value = metallic
        MATERIALS[name] = mat
    return MATERIALS[name]


class WeaponBuilder(Builder):
    def __init__(self, name, level, accent):
        super().__init__(name)
        self.detail = level == 0
        self.segments = 20 if self.detail else 8
        self.accent = accent

    def _mat_index(self, name):
        return super()._mat_index(self.accent if name == "accent" else name)

    def panel(self, profile, width, mat, x=0):
        self.rings([[(side, y, z) for y, z in profile]
                    for side in (x - width / 2, x + width / 2)], mat)

    def beam(self, start, end, width, thickness, mat, x=0):
        y0, z0 = start
        y1, z1 = end
        self.box((width, math.hypot(y1 - y0, z1 - z0), thickness),
                 (x, (y0 + y1) / 2, (z0 + z1) / 2), mat,
                 (math.atan2(z1 - z0, y1 - y0), 0, 0))

    def pin(self, y, z, x, radius, depth=0.005, mat="dark"):
        self.cylinder(radius, depth, (x, y, z), mat,
                      segments=self.segments, rot=(0, math.pi / 2, 0))

    def rings(self, sections, mat, *, closed=False, smooth_bands=()):
        """同じ頂点数の断面をつなぎ、端を閉じるか断面を一周させる。"""
        rings = [[self.bm.verts.new(point) for point in section] for section in sections]
        faces = []
        for first, second in zip(rings, rings[1:] + (rings[:1] if closed else [])):
            for i, current in enumerate(first):
                j = (i + 1) % len(first)
                faces.append(self.bm.faces.new((current, first[j], second[j], second[i])))
        if not closed:
            faces.extend((self.bm.faces.new(list(reversed(rings[0]))), self.bm.faces.new(rings[-1])))
        bmesh.ops.recalc_face_normals(self.bm, faces=faces)
        index = self._mat_index(mat)
        for face in faces:
            face.material_index = index
        # 円筒の側面を滑らかにし、端面を平らに残す。
        count = len(rings[0])
        for band in smooth_bands:
            for face in faces[band * count:(band + 1) * count]:
                face.smooth = True

    def hex_shroud(self, sections, z):
        self.rings([
            [(rx * math.cos(a), y, z + rz * math.sin(a))
             for a in (i * math.tau / 6 for i in range(6))]
            for y, rx, rz in sections
        ], "alloy")

    def muzzle(self, back, front, z, radius, bore):
        """先端の見える範囲にだけ暗いくぼみをつくる。"""
        circle = [(math.cos(a), math.sin(a))
                  for a in (i * math.tau / self.segments for i in range(self.segments))]
        self.rings([
            [(r * u, y, z + r * v) for u, v in circle]
            for y, r in ((back, radius), (front, radius), (front, bore), (back, bore))
        ], "alloy", closed=True, smooth_bands=(0, 2))
        self.cylinder(radius * 0.86, (front - back) / 2,
                      (0, back + (front - back) / 8, z), "dark",
                      segments=self.segments, rot=(math.pi / 2, 0, 0))

    def finish(self, bevel_width, origin=(0, 0, 0)):
        mesh = bpy.data.meshes.new(self.name)
        if origin != (0, 0, 0):
            bmesh.ops.translate(self.bm, verts=list(self.bm.verts), vec=-Vector(origin))
        self.bm.normal_update()
        self.bm.to_mesh(mesh)
        self.bm.free()
        for name in self.mats:
            mesh.materials.append(material(name))
        obj = bpy.data.objects.new(self.name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        obj.location = origin
        if self.detail:
            bevel = obj.modifiers.new("Bevel", "BEVEL")
            bevel.width = bevel_width
            bevel.segments = 2
            bevel.limit_method = "ANGLE"
            normals = obj.modifiers.new("Weighted normals", "WEIGHTED_NORMAL")
            normals.keep_sharp = True
        return obj


def ejection_shell(builder, start, end, floor, roof, outside, x):
    """側面をつないだまま、右側だけ二つの縁と奥の面でくぼみを作る。"""
    center = (start + end) / 2
    length = end - start
    builder.box((outside, length + 0.005, 0.008), (x, center, roof), "alloy")
    builder.box((outside + 0.002, length + 0.005, 0.008), (x, center, floor), "alloy")
    for y in (start, end):
        builder.box((outside - 0.001, 0.007, roof - floor - 0.003),
                    (x - 0.003, y, (roof + floor) / 2), "alloy")


def sights(builder, rear, front, base, line, width):
    for y, length in ((rear, 0.024), (front, 0.018)):
        builder.box((width, length, line - base - 0.003),
                    (0, y, (base + line - 0.003) / 2), "dark")
    for side in (-1, 1):
        builder.box((0.005, 0.012, 0.007), (side * width * 0.33, rear, line - 0.0015), "alloy")
    builder.box((0.005, 0.010, 0.006), (0, front, line - 0.003), "accent")


def magazine(level, accent, origin, profile, width, shoe, slats, bevel):
    builder = WeaponBuilder("magazine", level, accent)
    builder.panel(profile, width, "polymer")
    builder.panel(shoe, width + 0.006, "dark")
    if builder.detail:
        for side, y, z, angle in slats:
            builder.box((0.005, 0.006, 0.052),
                        (side * (width / 2 - 0.001), y, z), "alloy", (angle, 0, 0))
    return builder.finish(bevel, origin)


def bolt(level, accent, origin, width, radius, bevel):
    builder = WeaponBuilder("bolt", level, accent)
    x, y, z = origin
    builder.pin(y, z, x + width * 0.34, radius * 0.61, width, "dark")
    builder.pin(y, z, x + width * 0.77, radius, width * 0.49, "alloy")
    if builder.detail:
        builder.pin(y, z, x + width * 0.96, radius * 0.46, 0.004, "accent")
    return builder.finish(bevel, origin)


def ar_kite(level):
    """角張った上部フレームと六角形の前部を持つ橙色のライフル。"""
    name, accent = f"ar_kite_lod{level}", "ember"
    builder = WeaponBuilder(name, level, accent)
    # 上部の長い折れ線と、前後で高さを変えた開口ストック。
    builder.panel(((-.107, .013), (-.092, .067), (-.067, .079), (.245, .079),
                   (.291, .054), (.275, .018), (.197, -.029), (-.068, -.025)),
                  .062, "alloy")
    builder.panel(((-.087, .010), (.210, .014), (.224, -.005), (.191, -.039),
                   (.140, -.046), (.101, -.020), (.037, -.018), (.014, -.039),
                   (-.049, -.034)), .074, "polymer")
    builder.beam((-.306, .047), (-.080, .047), .045, .026, "alloy")
    builder.beam((-.304, -.054), (-.172, -.030), .037, .020, "polymer")
    builder.beam((-.180, -.031), (-.089, .049), .038, .023, "polymer")
    builder.panel(((-.312, -.066), (-.312, .054), (-.292, .056), (-.284, -.045),
                   (-.298, -.069)), .056, "polymer")
    builder.panel(((-.046, .008), (.028, .002), (.017, -.041), (-.022, -.135),
                   (-.076, -.136), (-.079, -.120)), .044, "polymer")
    builder.beam((.019, -.025), (.038, -.073), .027, .010, "dark")
    builder.beam((.036, -.071), (.102, -.067), .030, .009, "alloy")
    builder.beam((.100, -.068), (.132, -.021), .031, .010, "alloy")
    builder.panel(((.056, -.015), (.069, -.018), (.063, -.039), (.052, -.055),
                   (.045, -.055), (.054, -.038)), .015, "dark")

    builder.hex_shroud(((.218, .035, .038), (.275, .047, .047), (.436, .042, .037),
                        (.471, .035, .032)), .034)
    builder.cylinder(.014, .044, (0, .481, .034), "dark", segments=builder.segments,
                     rot=(math.pi / 2, 0, 0))
    builder.muzzle(.494, .528, .034, .022, .011)
    ejection_shell(builder, .035, .120, .025, .063, .012, .031)
    builder.box((.041, .272, .009), (0, .069, .080), "dark")
    sights(builder, -.066, .433, .065, .109, .030)
    for side in (-1, 1):
        builder.panel(((.252, .040), (.281, .060), (.350, .057), (.315, .043)),
                      .007, "accent", side * .037)
    if builder.detail:
        for y in (-.044, .005, .029, .053, .077, .101, .125, .149, .173, .197):
            builder.box((.044, .012, .006), (0, y, .085), "alloy")
        for side in (-1, 1):
            for i in range(7):
                builder.box((.006, .035, .007),
                            (side * .021, -.030 - i * .0034, -.046 - i * .010),
                            "dark", (.20, 0, 0))
            for i in range(5):
                y = .361 + i * .016
                builder.panel(((y - .010, .027), (y, .042),
                               (y + .008, .041), (y - .001, .026)),
                              .007, "dark", side * (.042 - i * .00075))
            for y, z, x in ((-.066, .037, .030), (.176, .033, .030),
                            (.150, -.025, .036), (-.270, .048, .022)):
                builder.pin(y, z, side * x, .006)
        builder.box((.004, .058, .012), (.030, -.007, .049), "dark")
        for z in (.042, .056):
            builder.box((.006, .062, .005), (.032, -.007, z), "alloy")

    mag_origin = (0, .166, -.035)
    mag = magazine(level, accent, mag_origin,
                   ((.132, -.030), (.190, -.030), (.219, -.164), (.208, -.175),
                    (.155, -.168), (.142, -.138)),
                   .047, ((.150, -.154), (.215, -.159), (.224, -.174), (.213, -.182),
                          (.154, -.176)),
                   [(side, .166 + i * .011, -.119, .16)
                    for side in (-1, 1) for i in range(4)], .0016)
    handle = bolt(level, accent, (.034, .082, .046), .011, .010, .0012)
    sockets = socket_points((0, .528, .034), (.035, .075, .046),
                            (0, -.066, .109), (0, .433, .109),
                            mag_origin, (0, .326, -.004))
    return builder.finish(.0017), (mag, handle), sockets


def smg_moth(level):
    """短い胴体に前傾弾倉と青緑のブリッジを組み合わせた短機関銃。"""
    name, accent = f"smg_moth_lod{level}", "lagoon"
    builder = WeaponBuilder(name, level, accent)
    builder.panel(((-.107, -.012), (-.102, .052), (-.066, .074), (.202, .070),
                   (.261, .042), (.266, .007), (.222, -.036), (.041, -.040),
                   (.017, -.025), (-.065, -.029)), .072, "alloy")
    builder.panel(((-.174, -.052), (-.181, .041), (-.155, .056), (-.083, .041),
                   (-.071, .007), (-.107, -.028)), .053, "polymer")
    builder.panel(((-.184, -.058), (-.184, .048), (-.167, .053), (-.160, -.048),
                   (-.170, -.061)), .061, "dark")
    builder.panel(((-.067, .003), (.030, .004), (.010, -.045), (-.026, -.127),
                   (-.071, -.130), (-.083, -.113)), .055, "polymer")
    builder.panel(((.095, -.022), (.206, -.024), (.226, -.047), (.189, -.059),
                   (.118, -.049)), .078, "polymer")
    builder.beam((.019, -.026), (.036, -.076), .032, .010, "dark")
    builder.beam((.034, -.074), (.091, -.073), .035, .012, "alloy")
    builder.beam((.089, -.076), (.111, -.031), .038, .012, "alloy")
    builder.panel(((.048, -.030), (.064, -.032), (.058, -.054), (.048, -.065),
                   (.044, -.061)), .015, "dark")

    # ブリッジ下面の空間で短い胴体と照準台を見分けられるようにする。
    builder.panel(((-.106, .045), (-.058, .060), (-.051, .106), (-.095, .106)),
                  .044, "polymer")
    builder.panel(((.175, .068), (.214, .057), (.251, .063), (.229, .107),
                   (.199, .106)), .047, "polymer")
    builder.panel(((-.104, .096), (-.091, .115), (.218, .115), (.244, .098),
                   (.213, .095), (-.056, .095)), .054, "alloy")
    sights(builder, -.077, .212, .109, .127, .034)
    ejection_shell(builder, .050, .146, .018, .056, .013, .036)
    builder.cylinder(.018, .050, (0, .276, .027), "dark", segments=builder.segments,
                     rot=(math.pi / 2, 0, 0))
    builder.muzzle(.293, .363, .027, .030, .012)
    for side in (-1, 1):
        builder.panel(((.146, .010), (.185, .035), (.238, .030), (.204, .007)),
                      .008, "accent", side * .035)
    if builder.detail:
        for i in range(10):
            builder.box((.046, .014, .006), (0, -.051 + i * .026, .115), "dark")
        for side in (-1, 1):
            for i in range(7):
                builder.box((.006, .031, .006), (side * .027, -.032 - i * .0045,
                            -.042 - i * .010), "dark", (.25, 0, 0))
            for i in range(4):
                y = .175 + i * .014
                builder.panel(((y - .009, -.015), (y, -.006), (y + .005, -.005),
                               (y - .003, -.015)), .007, "dark", side * .036)
            for y, z in ((-.081, .016), (-.040, .058), (.006, .007), (.172, .050),
                         (.224, .005)):
                builder.pin(y, z, side * .035, .0055)
        for i in range(5):
            builder.panel(((-.055 + i * .014, .036), (-.048 + i * .014, .051),
                           (-.042 + i * .014, .051), (-.050 + i * .014, .036)),
                          .005, "dark", .035)

    mag_origin = (0, .157, -.048)
    mag = magazine(level, accent, mag_origin,
                   ((.126, -.034), (.187, -.035), (.235, -.142), (.220, -.158),
                    (.174, -.153)),
                   .054, ((.166, -.141), (.231, -.136), (.240, -.152), (.224, -.162),
                          (.176, -.161)),
                   [(side, .176 + i * .010, -.115, .38)
                    for side in (-1, 1) for i in range(4)], .0018)
    handle = bolt(level, accent, (.039, .091, .040), .012, .011, .0012)
    sockets = socket_points((0, .363, .027), (.039, .103, .038),
                            (0, -.077, .127), (0, .212, .127),
                            mag_origin, (0, .223, -.029))
    return builder.finish(.0016), (mag, handle), sockets


def pistol_wren(level):
    """後傾の握りと斜めに落としたスライドを持つ黄色の拳銃。"""
    name, accent = f"pistol_wren_lod{level}", "saffron"
    builder = WeaponBuilder(name, level, accent)
    builder.panel(((-.050, .033), (.114, .033), (.104, .006), (.080, .001),
                   (.030, -.008), (.015, -.020), (-.019, -.033), (-.053, -.008),
                   (-.058, .015)), .035, "polymer")
    builder.panel(((-.037, .009), (.020, .005), (.015, -.024), (-.019, -.085),
                   (-.060, -.084), (-.065, -.074), (-.054, -.025)), .046, "polymer")
    builder.beam((.012, -.019), (.031, -.044), .027, .008, "polymer")
    builder.beam((.029, -.042), (.065, -.039), .026, .007, "polymer")
    builder.beam((.063, -.041), (.088, .009), .027, .008, "polymer")
    builder.panel(((.032, .011), (.044, .012), (.048, -.001), (.044, -.015),
                   (.034, -.029), (.029, -.028), (.034, -.015), (.037, -.002)),
                  .010, "dark")
    for side in (-1, 1):
        builder.panel(((-.039, -.023), (-.007, -.024), (-.020, -.047), (-.038, -.052),
                       (-.048, -.046)), .009, "accent", side * .020)
    if builder.detail:
        for side in (-1, 1):
            for i in range(5):
                builder.box((.006, .021, .0032),
                            (side * .022, -.029 - i * .003, -.0565 - i * .0058),
                            "dark", (.24, 0, 0))
            for y, z in ((-.034, .006), (.005, -.009), (.055, .012)):
                builder.pin(y, z, side * .0185, .0037)

    slide_origin = (0, -.035, .041)
    slide = WeaponBuilder("slide", level, accent)
    # 芯を一段狭くし、右の排莢口に奥行きを残す。
    slide.panel(((-.066, .040), (-.057, .058), (-.047, .065), (.081, .065),
                 (.126, .057), (.137, .044), (.128, .028), (-.050, .030)),
                .030, "alloy")
    slide.panel(((-.061, .039), (-.051, .057), (.021, .059), (.023, .033),
                 (-.044, .032)), .040 if slide.detail else .044, "alloy")
    slide.panel(((.073, .034), (.077, .060), (.109, .061), (.133, .049),
                 (.125, .032)), .042, "alloy")
    slide.box((.011, .060, .027), (-.015, .047, .047), "alloy")
    ejection_shell(slide, .023, .073, .035, .058, .011, .015)
    slide.muzzle(.127, .143, .045, .0105, .0052)
    sights(slide, -.045, .104, .058, .077, .021)
    if slide.detail:
        for side in (-1, 1):
            for i in range(6):
                y = -.049 + i * .010
                slide.panel(((y, .036), (y + .009, .055), (y + .013, .055),
                             (y + .004, .036)), .006, "dark", side * .021)
            slide.box((.006, .019, .006), (side * .020, .096, .050), "accent", (-.22, 0, 0))

    mag_origin = (0, -.039, -.075)
    mag = magazine(level, accent, mag_origin,
                   ((-.054, -.081), (-.023, -.084), (.007, -.016), (-.023, -.012)),
                   .026, ((-.062, -.081), (-.017, -.082), (-.020, -.091), (-.058, -.092)),
                   [], .0010)
    sockets = socket_points((0, .143, .045), (.016, .048, .046),
                            (0, -.045, .077), (0, .104, .077),
                            mag_origin, (0, -.004, -.059))
    return builder.finish(.0014), (mag, slide.finish(.0013, slide_origin)), sockets


def socket_points(muzzle, ejection, sight_rear, sight_front, magazine, grip_support):
    return dict(muzzle=muzzle, ejection=ejection, sight_rear=sight_rear,
                sight_front=sight_front, magazine=magazine, grip_support=grip_support)


WEAPONS = (
    (ar_kite, "assault_rifle", (.80, .90)),
    (smg_moth, "submachine_gun", (.50, .60)),
    (pistol_wren, "handgun", (.19, .22)),
)


def make_objects(maker, level):
    root, moving, positions = maker(level)
    sockets = {}
    for name, position in positions.items():
        empty = bpy.data.objects.new("socket_" + name, None)
        bpy.context.scene.collection.objects.link(empty)
        empty.parent = root
        empty.location = position
        sockets[name] = empty
    for part in moving:
        part.parent = root
    return root, moving, sockets


def accessor_bounds(document):
    """JSON チャンクの POSITION 境界からシーンの境界を求める。"""
    def corners(index, parent):
        node = document["nodes"][index]
        matrix = compose(parent, node_matrix(node))
        if "mesh" in node:
            for primitive in document["meshes"][node["mesh"]]["primitives"]:
                accessor = document["accessors"][primitive["attributes"]["POSITION"]]
                for point in itertools.product(*zip(accessor["min"], accessor["max"])):
                    yield transform(matrix, point)
        for child in node.get("children", []):
            yield from corners(child, matrix)

    return bounds(point for index in document["scenes"][0]["nodes"]
                  for point in corners(index, IDENTITY))


def dump_manifest(manifest):
    # 文字列リテラルには触れず、浮動小数だけ小数点以下 4 桁にそろえる。
    literals = re.compile(r'"(?:[^"\\]|\\.)*"|-?\d+(?:\.\d+(?:[eE][+-]?\d+)?|[eE][+-]?\d+)')
    source = json.dumps(manifest, ensure_ascii=False, indent=2, allow_nan=False)
    return literals.sub(lambda match: match[0] if match[0].startswith('"') else
                        f"{round(float(match[0]), 4) or 0.0:.4f}", source) + "\n"


def export_weapons(out):
    budget = json.loads((PROPS_TOOLS / "budgets.json").read_text(encoding="utf-8"))["weapons"]
    weapons = {}
    for maker, role, length_range in WEAPONS:
        lods = []
        definition = {"description": maker.__doc__, "role": role, "size": None, "bounds": None,
                      "lods": lods, "sockets": None, "nodes": None}
        reference = None
        for level, use in enumerate(("first_person", "third_person")):
            root, moving, sockets = make_objects(maker, level)
            file = f"{root.name}.glb"
            path = out / file
            objects = [root, *moving, *sockets.values()]
            export_glb(objects, path)
            document, binary = read_glb(path)
            low, high = accessor_bounds(document)
            stats = inspect_glb(path, weapons=True, glb=(document, binary))
            if level == 0:
                reference = stats
                positions = {name: list(to_gltf(empty.location)) for name, empty in sockets.items()}
                positions["ejection"] = {"position": positions["ejection"],
                                         "direction": [0.96, 0.28, 0.0]}
                definition.update(size=list(stats.size), bounds={"min": list(low), "max": list(high)},
                                  sockets=positions, nodes=[root.name, *(obj.name for obj in moving)])
            check_weapon_nodes(document, root.name, definition, low[2])
            require(length_range[0] <= high[2] - low[2] <= length_range[1],
                    f"{file} の全長が指定範囲外")
            lod = {"level": level, "file": file, "triangles": stats.triangles,
                   "materials": stats.materials, "use": use}
            problems = list(validate_lod(stats, lod, definition, "weapons", maker.__name__,
                                         reference, reference if level else None, budget))
            require(not problems, f"{file} ({', '.join(problems)})")
            lods.append(lod)
            for obj in reversed(objects):
                mesh = obj.data
                bpy.data.objects.remove(obj, do_unlink=True)
                if mesh is not None:
                    bpy.data.meshes.remove(mesh)
        weapons[maker.__name__] = definition
    manifest = {"version": 1, "units": "meters", "coordinate_system": COORDINATE_SYSTEM,
                "origin": "grip", "weapons": weapons}
    (out / "weapons.json").write_text(dump_manifest(manifest), encoding="utf-8")
    return weapons


def point_camera(camera, position, target):
    camera.location = position
    camera.rotation_euler = (Vector(target) - camera.location).to_track_quat("-Z", "Y").to_euler()


def preview_setup():
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 48
    scene.cycles.use_denoising = True
    scene.cycles.seed = 7
    scene.render.resolution_x = 1280
    scene.render.resolution_y = 720
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    world = bpy.data.worlds.new("Preview world")
    world.use_nodes = True
    background = world.node_tree.nodes.get("Background")
    background.inputs["Color"].default_value = (0.26, 0.26, 0.26, 1)
    background.inputs["Strength"].default_value = 0.8
    scene.world = world

    for name, position, power, size in (
        ("Key", (1.9, -.5, 2.0), 150, 1.50),
        ("Fill", (1.2, 1.5, -.45), 65, 1.20),
        ("Rim", (-1.3, .5, 1.25), 120, 1.10),
        ("Rear", (-.4, -1.9, .65), 75, 1.10),
    ):
        data = bpy.data.lights.new(name, "AREA")
        data.energy = power
        data.shape = "DISK"
        data.size = size
        light = bpy.data.objects.new(name, data)
        scene.collection.objects.link(light)
        point_camera(light, position, (0, 0, 0))
    data = bpy.data.cameras.new("Preview camera")
    data.clip_start = .01
    camera = bpy.data.objects.new("Preview camera", data)
    scene.collection.objects.link(camera)
    scene.camera = camera
    return camera


def preview(path, weapons):
    path.mkdir(parents=True, exist_ok=True)
    camera = preview_setup()
    models = {}
    for maker, _, _ in WEAPONS:
        variants = []
        for level in range(2):
            root, moving, _ = make_objects(maker, level)
            variants.append((root, *moving))
        models[maker.__name__] = variants

    def show(visible):
        for variants in models.values():
            for group in variants:
                for obj in group:
                    obj.hide_render = obj not in visible

    camera.data.type = "ORTHO"
    camera.data.ortho_scale = 1.70
    point_camera(camera, (3, 0, 0), (0, 0, 0))
    visible = []
    for (name, variants), row in zip(models.items(), (.270, -.052, -.328)):
        root = variants[0][0]
        low, high = (weapons[name]["bounds"][key] for key in ("min", "max"))
        root.location = (0, (low[2] + high[2]) / 2, row - (low[1] + high[1]) / 2)
        visible.extend(variants[0])
    show(visible)
    render_preview(path / "weapons_overview.png")

    camera.data.ortho_scale = 2.06
    visible = []
    angle = math.radians(28)
    for (name, variants), row in zip(models.items(), (.352, -.032, -.359)):
        low, high = (weapons[name]["bounds"][key] for key in ("min", "max"))
        center = Vector((0, -(low[2] + high[2]) / 2, (low[1] + high[1]) / 2))
        for group, column in zip(variants, (-.50, .50)):
            root = group[0]
            scale = 1.45 if name == "pistol_wren" else 1.0
            root.scale = (scale,) * 3
            root.rotation_euler = (math.radians(10), 0, -angle)
            root.location = Vector((0, column, row)) - root.rotation_euler.to_matrix() @ (center * scale)
            visible.extend(group)
    show(visible)
    render_preview(path / "weapons_lod_compare.png")

    camera.data.type = "PERSP"
    camera.data.angle = math.radians(70)
    for name, variants in models.items():
        root = variants[0][0]
        root.location = (0, 0, 0)
        root.rotation_euler = (0, 0, 0)
        root.scale = (1, 1, 1)
        show(variants[0])
        point_camera(camera, (-.10, -.35, .12), (-.015, .29, .025))
        render_preview(path / f"weapon_{name}_fp.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True, help="GLB と JSON の出力先")
    parser.add_argument("--preview-dir", type=Path, help="確認用 PNG の出力先")
    args = parser.parse_args()

    bpy.ops.wm.read_factory_settings(use_empty=True)
    args.out.mkdir(parents=True, exist_ok=True)
    weapons = export_weapons(args.out)
    if args.preview_dir:
        preview(args.preview_dir, weapons)


if __name__ == "__main__":
    main()
