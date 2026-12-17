"""朝市、海上温室、潮力発電所の共有配置を作成する。標準ライブラリだけで実行可能。"""
import argparse
from pathlib import Path

from basin import steps, vector

OUTPUT = Path(__file__).resolve().parents[2] / "shared/src/duel/basin/districts.rs"


class District:
    def __init__(self, name, width, length, spawn):
        self.name = name
        self.spawn = spawn
        self.parts = []
        self.props = []
        x, z = width / 2, length / 2
        self.box("Floor", 0, 0, width, length, 0, -0.2, pair=False)
        self.box("Seawall", 0, z - 0.25, width, 0.5, 4.8)
        self.box("Seawall", x - 0.25, 0, 0.5, length - 1, 4.8)

    def box(self, kind, x, z, width, depth, roof, base=0, pair=True):
        """底面の中心、幅、奥行き、上端、下端の順。反対側も同時に作る。"""
        assert roof > base and width > 0 and depth > 0
        for sign in (1, -1) if pair else (1,):
            low = vector((sign * x - width / 2, base, sign * z - depth / 2))
            high = vector((sign * x + width / 2, roof, sign * z + depth / 2))
            self.parts.append(f"        Part::new(Surface::{kind}, {low}, {high}),")

    def prop(self, kind, x, z, turns=0, y=0):
        for s in (1, -1):
            pos = vector([s * x, y, s * z])
            q = turns if s == 1 else (turns + 2) % 4
            self.props.append(
                f"        PropDef {{ kind: PropKind::{kind}, position: Vec3::from_array({pos}), quarter_turns: {q} }},"
            )

    def aisle(self, x, z, width, depth, height):
        self.box("Awning", x, z, width, depth, height + 0.42, height)
        for dx in [-1, 1]:
            for dz in [-1, 1]:
                self.box("Pillar", x + dx * (width / 2 - 0.5),
                         z + dz * (depth / 2 - 0.5), 0.56, 0.56, height)

    def rust(self):
        return "\n".join([
            "#[rustfmt::skip]",
            f"pub(super) const {self.name}: Site = Site {{",
            f"    spawns: starts({self.spawn}.0),",
            "    parts: &[", *self.parts, "    ],",
            "    props: &[", *self.props, "    ],",
            "};",
        ])


def market():
    d = District("MARKET", 64, 92, 33)
    # 競りの時計を囲む広場。魚の屋台は切り妻の建物の間に置く。
    d.box("Heart", 0, 0, 3.8, 3.8, 7.6, pair=False)
    d.box("Kiosk", -9.4, 1, 4, 8, 3.35)
    d.box("Bed", 4.8, 6, 5.2, 2, 1.12)
    d.box("Bed", -4.9, 11.5, 3.8, 1.8, 1.05)
    d.box("Kiosk", 5.4, 15.8, 4, 5.4, 3.65)
    d.box("Shop", -12.3, 16.6, 10, 9.2, 6)
    d.box("Shop", 14.7, 11.8, 7.2, 8.6, 5.35)
    d.box("Kiosk", -16.6, 5.2, 4.6, 4.3, 3.55)
    d.box("Bed", 17.8, 1.8, 2.2, 3.4, 1.12)
    # 幅 4 m の競り桟敷。両端に階段を下ろし、正面の門は時計台へ開けておく。
    d.box("Bridge", 0, 28, 19, 4, 3, 2.52)
    for s in (-1, 1):
        for x, height in steps(s * 9.5, 16, 3):
            d.box("Step", x, 28, 0.5, 4, height)
        d.box("Pillar", s * 9, 28, 1, 4, 2.52)
        d.box("Pillar", s * 4.5, 29.4, 0.72, 0.72, 2.52)
        d.box("Partition", s * 5.9, 26.22, 5.8, 0.44, 4.04, 3)
    d.box("Partition", 0, 29.8, 8, 0.40, 4.04, 3)
    d.box("Partition", 6.2, 27.2, 0.42, 2.4, 2.25)
    # 店の衝立。切れ目から屋台脇と時計広場を行き来できる。
    d.box("Partition", -7.3, 6.8, 4.6, 0.48, 2.34)
    d.box("Partition", -10.6, 8.8, 0.48, 3.3, 2.16)
    # 長いアーケードと海に面した二列目の脇道。
    d.aisle(25.6, 0, 9.4, 29, 4.8)
    for z in (-10, 4):
        d.box("Kiosk", 24.9, z, 3.8, 4.8, 3.4)
    d.box("Bed", 29, -3.4, 2.6, 4, 1.12)
    d.box("Shop", 24.8, 23.8, 7.4, 10, 6)
    d.box("Shop", -24.8, 29.2, 6.6, 17.2, 7.8)
    d.box("Kiosk", 12.9, 23.6, 7.4, 3.8, 3.4)
    d.box("Bed", -5.6, 24.7, 5, 2.2, 1.1)
    d.box("Kiosk", -14.7, 33.5, 6, 5.8, 3.8)
    d.box("Shop", 13.7, 36.8, 10, 8.4, 6.45)
    d.box("Shop", 0, 41.8, 10.8, 5.2, 6.8)
    d.box("Kiosk", 26.8, 38.2, 4, 5, 3.6)
    d.box("Bed", -15.8, 41.2, 6.2, 2.8, 1.08)
    for x, z in ((-4.8, 5.3), (14.9, 18.2), (-18.2, 23.2), (17.8, -8.3),
                 (24.9, 7.9), (7.7, 32.5), (28, 17), (-18.0, 27)):
        d.prop("CrateWood", x, z)
    for x, z in ((7.9, 13.8), (-8.4, 23), (23.4, 7.5), (8, 34)):
        d.prop("DrumMetal", x, z)
    return d


def grove():
    d = District("GROVE", 92, 104, 38)
    # 原木と散策路。高さの異なる植え込みの間に放射状の道を残す。
    d.box("Heart", 0, 0, 6.8, 6.8, 1.1, pair=False)
    d.box("Trunk", 0, 0, 2, 2, 9.6, 1.1, pair=False)
    d.box("Bed", 0, 12, 9.8, 3.8, 1.18)
    d.box("Bed", 11.8, 0, 3.8, 9.6, 1.14)
    d.box("Kiosk", -10, 10, 5.6, 5.6, 4.85)
    d.box("Bed", 11.6, 10, 4.4, 5.4, 1.2)
    # 樹冠の高さへ近づく観察回廊。両岸の回廊の間は、地上から横切れる。
    d.box("Bridge", 15.75, 0, 3.5, 25, 3.75, 3.22)
    for s in (-1, 1):
        for z, height in steps(s * 12.5, 20, 3.75):
            d.box("Step", 15.75, z, 3.5, 0.5, height)
        d.box("Pillar", 15.75, s * 12, 3.5, 1, 3.22)
        d.box("Pillar", 15.75, s * 4.8, 0.76, 0.76, 3.22)
        d.box("Partition", 14.16, s * 7.25, 0.32, 6.5, 4.72, 3.75)
        d.box("Partition", 17.34, s * 4, 0.32, 7.6, 4.72, 3.75)
    d.box("Partition", 8.6, 14.85, 5.2, 0.52, 2.42)
    d.box("Partition", 12.7, 15.8, 0.46, 4, 2.28)
    # 四つの育苗温室と二つの水質検査棟。
    d.box("Shop", -22.6, 14, 10, 21, 7.8)
    d.box("Shop", 23.2, 17.6, 11, 16, 6.4)
    d.box("Kiosk", 21, 2.2, 5.6, 6.2, 4.6)
    d.box("Bed", 27, 2.7, 4, 7.8, 1.05)
    d.box("Bed", -11.4, 20.8, 3, 6.6, 1.08)
    d.box("Kiosk", 9, 23, 8, 5.6, 4.2)
    d.box("Bed", -4.3, 25.2, 7.4, 3.6, 1.12)
    # 採光屋根の渡り廊下、外周の研究室、広場。
    d.aisle(36.8, 0, 11.2, 31, 5.6)
    d.box("Bed", 36.8, 1.8, 3.4, 11.6, 1.18)
    d.box("Bed", 40, 19.2, 7, 4, 1.12)
    d.box("Shop", 37.2, 34, 10.8, 13.6, 7.2)
    d.box("Shop", -37.2, 26, 10.8, 13.6, 6.2)
    d.box("Kiosk", -39.4, 41.2, 6.8, 8.8, 4.6)
    d.box("Bed", -26.1, 38, 6.4, 3.8, 1.16)
    d.box("Shop", -14.8, 35, 10.8, 13.2, 6.2)
    d.box("Bed", 8.6, 36.2, 3.2, 9.4, 1.1)
    d.box("Shop", 19.2, 39.1, 9.6, 16.6, 7.6)
    d.box("Kiosk", -1.8, 46.6, 12, 5.8, 4.3)
    d.box("Bed", 33.7, 46.7, 9.2, 3.6, 1.06)
    d.box("Kiosk", -23.5, 47.4, 9.6, 4.8, 4.6)
    d.box("Bed", 32.9, 10.6, 1.7, 4.6, 1.06)
    for x,z in ((-16.7, 25.4), (-5.9, 35), (-25, 34.1), (32.6, 24),
                (37.4, 8.8), (4.1, 28.4), (3.8, 14.6), (-9.2, 4.2)):
        d.prop("DrumMetal", x, z)
    return d


def plant():
    d = District("PLANT", 88, 144, 50)
    # 中央整備橋。左右から 18 段で上り、床下は南北に通れる。
    d.box("Bridge", 0, 0, 30, 7, 3.375, 2.8, pair=False)
    d.box("Pillar", 14.5, 0, 1, 7, 2.8)
    d.box("Pillar", 6.8, 0, 1.8, 6.4, 2.8)
    for x, height in steps(15, 18, 3.375):
        d.box("Step", x, 0, 0.5, 7, height)
    # 南北に張り出す踊り場を増設。橋下の中央通路を塞がず、四方向から上がれる。
    d.box("Bridge", 6, 5, 4, 3, 3.375, 2.8)
    d.box("Pillar", 6, 6, 4, 1, 2.8)
    for z, height in steps(6.5, 18, 3.375):
        d.box("Step", 6, z, 4, 0.5, height)
    d.box("Partition", 4.16, 5.0, 0.32, 2.8, 4.43, 3.375)
    d.box("Partition", 7.84, 5.0, 0.32, 2.8, 4.43, 3.375)
    d.box("Partition", 2.6, 4.1, 0.54, 3.6, 2.31)
    d.box("Partition", -5.8, 6.5, 3.6, 0.54, 2.45)
    d.box("Bed", 10.75, 2.94, 4.4, 0.68, 4.395, 3.375)
    d.box("Bed", -10.5, 6.6, 4.6, 1.4, 1.2)
    # 水車とタービン棟。開始地点の奥に整備棟、中央へ向かう通路に点検区画を置く。
    d.box("Turbine", -1.5, 14.5, 10, 9.8, 8.3)
    d.box("Turbine", 31.5, 1.6, 9, 10, 9.4)
    d.box("Kiosk", -18, 14.9, 9.4, 8.6, 4.6)
    d.box("Bed", 10.4, 10.6, 3.2, 5.6, 1.2)
    d.box("Shop", 17.8, 22, 10.6, 16.4, 8.5)
    d.box("Shop", -31.7, 22.4, 10.8, 25.4, 9.4)
    d.aisle(33, 23.2, 13, 23, 6.8)
    d.box("Bed", 32.2, 27, 3.6, 6, 1.35)
    d.box("Turbine", 32.2, 17.4, 6.4, 7, 5.8)
    d.box("Bed", 3.5, 26.8, 6, 2.4, 1.25)
    d.box("Shop", -12.4, 29.2, 14, 10.8, 6.4)
    d.box("Kiosk", 7.5, 36, 8.8, 8, 4.9)
    d.box("Bed", 21.2, 35.6, 5, 4, 1.35)
    d.box("Turbine", -17.1, 44.2, 9.6, 11.2, 9.2)
    d.box("Bed", -6.5, 41, 2.6, 6, 1.25)
    d.box("Shop", 32.7, 48, 12.6, 13.2, 7.7)
    d.box("Kiosk", -32.2, 48, 11, 14.6, 4.6)
    d.box("Shop", 12.8, 52.8, 10, 15.6, 7.4)
    d.box("Shop", -3.6, 63.6, 14.2, 9.4, 7)
    d.box("Turbine", -22.8, 62.6, 11, 10, 8.2)
    d.box("Kiosk", 25.8, 63.8, 14.2, 8.8, 5.6)
    d.box("Bed", -36.3, 62.5, 5.8, 3.6, 1.35)
    for x, z, q in ((-10.3, 16, 1), (9, 20.7, 1), (-22.5, 29, 1), (31.2, -7.8, 0),
                    (15.6, 41.6, 0), (-6, 54, 0), (38.3, 61.7, 1), (-33, 38.3, 0)):
        d.prop("ContainerSteel", x, z, q)
    for x, z in ((1.7, 8.9), (6.5, 18.3), (21.85, -4.9), (-23.5, 43.2),
                 (-11.7, 5.6), (-11.9, 19), (6.9, 48.4), (4.6, 30.6)):
        d.prop("DrumMetal", x, z)
    for x, z in ((15.6, 5.9), (2.1, 23.1), (28.6, 24.3), (39, -18),
                 (-17.4, 36.2), (8.8, 42.8), (-9, 56.8), (19.4, 56.8)):
        d.prop("BarrierConcrete", x, z)
    return d


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="既存の配置表と照合する")
    doc = """// tools/maps/districts.py で生成。手で変更しない。
use super::{Part, PropDef, PropKind, Site, Surface, Vec3, starts};
"""
    for site in (market(), grove(), plant()):
        doc += "\n" + site.rust() + "\n"
    if parser.parse_args().check:
        if OUTPUT.read_text() != doc:
            raise SystemExit("配置表を tools/maps/districts.py で再生成してください")
    else:
        OUTPUT.write_text(doc)
