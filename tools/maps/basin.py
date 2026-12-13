"""1対1の船溜まりを180度回転対称に生成する。外部パッケージは不要。"""
import argparse
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "shared/src/duel/basin/layout.rs"


def vector(values):
    return "[" + ", ".join(str(float(v)) for v in values) + "]"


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

    # 岸壁と出撃地点の色帯。各陣地の背後にも退避できる余白を取る。
    box("Floor", (-16, -0.2, -16), (16, 0, 16), False)
    box("Seawall", (-16, 0, 15.6), (16, 4.2, 16))
    box("Seawall", (15.6, 0, -15.6), (16, 4.2, 15.6))
    box("Blue", (-16, 4.2, 15.6), (16, 4.6, 16))
    box("Blue", (-4.5, 0, 15.4), (4.5, 3.2, 15.6))
    box("Light", (-3.6, 2.6, 15.35), (3.6, 2.8, 15.4))
    for x in (-1.8, 1.7):
        box("Stripe", (x, 0.002, 9), (x + 0.1, 0.006, 13))
    box("Stripe", (-1.8, 0.002, 9), (1.8, 0.006, 9.10))

    # 中央の制御棟。出撃直後の直線を遮り、左右の低い通路へ誘導する。
    box("Frame", (-1.5, 0, -1.25), (1.5, 2.8, 1.25), False)
    box("Crane", (-1.65, 2.8, -1.4), (1.65, 3.15, 1.4), False)
    box("Light", (-1.2, 2.2, 1.25), (1.2, 2.42, 1.28))
    box("Blue", (-0.50, 0, 1.25), (0.50, 1.76, 1.33))
    for x in (-3.0, 2.91):
        for z in (1, 3, 5, 7):
            box("Stripe", (x, 0.002, z), (x + 0.09, 0.006, z + 1.0))
    prop("ContainerSteel", -6.6, 0, 5.0, 1)
    prop("WallConcrete", 5.8, 0, 8.6)
    prop("SandbagWall", 5.3, 0, 3.4)
    prop("BarrierConcrete", -4.2, 0, 10.9, 1)
    prop("DrumMetal", 7.7, 0, 9.8)
    prop("CrateWood", -7.8, 0, 11.2)
    prop("CrateWood", -8.85, 0, 11.2)
    prop("CrateWood", -7.8, 1, 11.2)

    # 両岸の荷役デッキ。0.6 mずつジャンプで上り、反対側へ抜けられる。
    box("Deck", (10, 0, -7), (15.6, 1.8, 7))
    for low, high in ((7, 10), (-10, -7)):
        box("Deck", (10, 0, low), (15.6, 1.2, high))
    for low, high in ((10, 13), (-13, -10)):
        box("Deck", (10, 0, low), (15.6, 0.6, high))
    box("Stripe", (10.05, 1.801, -7), (10.20, 1.81, 7))
    prop("BarrierConcrete", 11.5, 1.8, 4.2, 1)
    prop("CrateWood", 14.3, 1.8, -4.5)
    # ティール色の骨組みと黄色のガントリー。通路の頭上は開けておく。
    for x in (10.5, 14.6):
        box("Frame", (x, 1.8, -0.45), (x + 0.65, 7.5, 0.45))
    box("Crane", (8, 7.5, -0.68), (16, 8.4, 0.68))
    box("Frame", (12.1, 8.4, -0.65), (14.6, 9.7, 0.65))
    box("Light", (12.08, 8.7, -0.66), (14.61, 9.3, 0.66))
    box("Frame", (8.4, 5.9, -0.08), (8.55, 7.5, 0.08))
    box("Crane", (7.65, 5.15, -0.55), (9.3, 5.9, 0.55))

    return "\n".join([
        "// tools/maps/basin.py で生成。手で変更しない。",
        "use super::{Part, PropDef, PropKind, Spawn, Surface, Vec3};",
        "",
        "#[rustfmt::skip]",
        "pub const SPAWNS: [Spawn; 2] = [",
        "    Spawn { position: Vec3::new(0.0, 0.0, 11.0), yaw: 0.0 },",
        "    Spawn { position: Vec3::new(0.0, 0.0, -11.0), yaw: std::f32::consts::PI },",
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
