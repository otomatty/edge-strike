"""1対1の船溜まりを180度回転対称に生成する。外部パッケージは不要。"""
import argparse
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "shared/src/duel/basin/layout.rs"


def vector(values):
    # 浮動小数点の端数が Rust の配置表に残らないよう、0.1 mm にそろえる。
    return "[" + ", ".join(str(round(float(v), 4)) for v in values) + "]"


def steps(edge, count, height):
    """踊り場の端から外側へ、各段の中心と上端を返す。最上段は踊り場そのもの。"""
    assert edge != 0 and count > 1 and 0 < height / count <= 0.20
    stride = 0.5 if edge > 0 else -0.5
    for i in range(1, count):
        yield edge + (i - 0.5) * stride, height * (count - i) / count


def layout():
    parts = []
    props = []

    def box(surface, low, high, pair=True):
        x, y, z = low
        a, b, c = high
        assert x < a and y < b and z < c
        parts.append(f"    Part::new(Surface::{surface}, {vector(low)}, {vector(high)}),")
        if pair:
            opposite = {"Blue": "Orange", "Orange": "Blue"}.get(surface, surface)
            box(opposite, (-a, y, -c), (-x, b, -z), False)

    def prop(kind, x, y, z, turns=0):
        for sign, rotation in [(1, turns), (-1, (turns + 2) % 4)]:
            point = vector([sign * x, y, sign * z])
            props.append(f"    PropDef {{ kind: PropKind::{kind}, position: Vec3::from_array({point}), quarter_turns: {rotation} }},")

    # 外周を48 × 56 mに広げる。出発地点の背後から両側の荷役回廊へ抜けられる。
    box("Floor", (-24, -0.2, -28), (24, 0, 28), False)
    box("Seawall", (-24, 0, 27.6), (24, 4.6, 28))
    box("Seawall", (23.6, 0, -27.6), (24, 4.6, 27.6))
    box("Blue", (-24, 4.6, 27.6), (24, 5.0, 28))
    box("Blue", (-4.5, 0, 27.4), (4.5, 3.3, 27.6))
    box("Light", (-3.6, 2.67, 27.35), (3.6, 2.87, 27.4))
    # 搬入口。柱を抜けると中央棟と二つのクレーンが同時に見える。
    box("Awning", (-5.8, 4.8, 11.35), (5.8, 5.46, 22.3))
    for x in (-4.95, 4.95):
        for z in (13, 20.8):
            box("Pillar", (x - 0.4, 0, z - 0.55), (x + 0.4, 4.8, z + 0.55))
    for x in (-1.8, 1.7):
        box("Stripe", (x, 0.002, 14), (x + 0.1, 0.006, 18))
    box("Stripe", (-1.8, 0.002, 14), (1.8, 0.006, 14.1))
    box("Terminal", (7.0, 0, 20.7), (15.2, 5.4, 26.4))
    box("Skid", (-13.6, 0, 21.5), (-10, 1.3, 23.6))
    prop("ContainerSteel", -7.7, 0, 21.8, 1)
    prop("CrateWood", -10.7, 0, 20.7)
    prop("DrumMetal", 6.8, 0, 19.4)

    # 中央の制御棟。角を落とした展望室と左右に張り出す庇が目印。
    box("Frame", (-1.92, 0, -1.62), (1.92, 3.55, 1.62), False)
    box("Awning", (-2.78, 3.55, -2.58), (2.78, 4.02, 2.58), False)
    box("Terminal", (-2.43, 4.02, -2.04), (2.43, 7.24, 2.04), False)
    box("Light", (-1.34, 2.64, 1.62), (1.34, 2.83, 1.66))
    box("Blue", (-0.72, 0, 1.62), (0.72, 2.48, 1.76))
    for x in (-3.0, 2.91):
        for z in range(1, 14, 2):
            box("Stripe", (x, 0.002, z), (x + 0.09, 0.006, z + 1.0))
    # 低い荷台・縦積みの貨物・ガラス張りの入出庫棟を別の輪郭で並べる。
    prop("ContainerSteel", -6.85, 0, 5.4, 1)
    prop("ContainerSteel", -6.85, 2.59, 5.4, 3)
    box("Skid", (-8.7, 0, 9.55), (-5.6, 1.32, 11.15))
    box("Terminal", (5.45, 0, 7.7), (9.65, 4.8, 12.7))
    prop("SandbagWall", 5.5, 0, 3.6)
    prop("BarrierConcrete", 4.9, 0, 6.85)
    prop("CrateWood", 8.7, 0, 5.9)
    prop("CrateWood", 8.7, 1, 5.9, 1)
    prop("DrumMetal", -5.05, 0, 10.4)
    prop("WallConcrete", -8, 0, 15.8)
    prop("BarrierConcrete", 7.25, 0, 16.8, 1)

    # 仕切りを片側ずつずらし、制御棟を回る近道と直線の回廊を分ける。
    box("Partition", (4.1, 0, 1.65), (7.65, 2.35, 2.06))
    box("Partition", (8.95, 0, -0.7), (9.4, 2.15, 2.5))

    # 内側の荷台は 0.6 m 刻み。外側はジャンプせず階段で荷台につながる。
    box("Deck", (10.35, 0, -7), (16.4, 1.8, 7))
    for low, high in ((7, 10), (-10, -7)):
        box("Deck", (10.35, 0, low), (13.5, 1.2, high))
    for low, high in ((10, 13), (-13, -10)):
        box("Deck", (10.35, 0, low), (13.5, 0.6, high))
    for edge in (-7, 7):
        for z, height in steps(edge, 12, 1.8):
            box("Step", (13.5, 0, z - 0.25), (16.4, height, z + 0.25))
    for x in (10.4, 16.2):
        box("Stripe", (x, 1.801, -7), (x + 0.15, 1.81, 7))
    prop("BarrierConcrete", 11.35, 1.8, 4.2, 1)
    prop("CrateWood", 11.9, 1.8, -4.5)
    for x in (10.72, 15.32):
        box("Frame", (x, 1.8, -0.54), (x + 0.74, 8.25, 0.54))
    box("Crane", (8, 8.25, -0.78), (18.5, 9.28, 0.78))
    box("Frame", (12.1, 9.28, -0.75), (15.1, 10.75, 0.75))
    box("Light", (12.08, 9.6, -0.76), (15.12, 10.31, 0.76))
    box("Frame", (8.7, 6.4, -0.08), (8.85, 8.25, 0.08))
    box("Crane", (7.85, 5.65, -0.55), (9.7, 6.4, 0.55))

    # 東西の回廊。両端の広場とデッキの間に一周できる道を通す。
    box("Awning", (16.65, 4.15, -11.8), (23.6, 4.87, 11.8))
    for z in (-10.2, -3.25, 3.25, 10.2):
        for x in (17.35, 22.95):
            box("Pillar", (x - 0.37, 0, z - 0.5), (x + 0.37, 4.15, z + 0.5))
    box("Skid", (21.34, 0, 0.6), (23.4, 1.26, 2.25))
    box("Skid", (17.0, 0, -7.3), (18.6, 1.12, -4.7))
    box("Stripe", (19.91, 0.002, -24.5), (20.09, 0.006, 24.5))
    box("Terminal", (13.7, 0, 15.65), (18.7, 4.3, 20.0))
    prop("ContainerSteel", 22.2, 0, 18.3, 1)
    prop("CrateWood", 14.3, 0, -18.1)
    prop("WallConcrete", 17.1, 0, -16.0)
    prop("BarrierConcrete", 17.85, 0, -23.0)
    prop("ContainerSteel", 11.7, 0, -16.7, 1)

    return "\n".join([
        "// tools/maps/basin.py で生成。手で変更しない。",
        "use super::{Part, PropDef, PropKind, Spawn, Surface, Vec3};",
        "",
        "#[rustfmt::skip]",
        "pub const SPAWNS: [Spawn; 2] = [",
        "    Spawn { position: Vec3::new(0.0, 0.0, 16.0), yaw: 0.0 },",
        "    Spawn { position: Vec3::new(0.0, 0.0, -16.0), yaw: std::f32::consts::PI },",
        "];",
        "",
        "#[rustfmt::skip]",
        "pub const PARTS: &[Part] = &[",
        *parts, "];", "",
        "#[rustfmt::skip]",
        "pub const PROPS: &[PropDef] = &[",
        *props, "];", "",
    ])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="保存済みの配置との差を検出する")
    args = parser.parse_args()
    generated = layout()
    if args.check:
        if OUTPUT.read_text(encoding="utf-8") != generated:
            raise SystemExit("配置が一致しません。python3 tools/maps/basin.py で再生成してください")
    else:
        OUTPUT.parent.mkdir(parents=True, exist_ok=True)
        OUTPUT.write_text(generated, encoding="utf-8", newline="\n")
