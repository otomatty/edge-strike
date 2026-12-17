//! 目の高さに開口を残したヘルメットと、髪を後ろに出す野戦帽。
use super::*;
use std::f32::consts::FRAC_PI_2;

const PAD: Ink = [27, 33, 36];
const JOINT: Ink = [106, 115, 112];
const LINER: Ink = [47, 56, 59];
const STEEL: Ink = [78, 97, 109];
const SAND: Ink = [160, 147, 105];

pub(super) fn equip(m: &mut Model, band: &mut Model, player: usize, close: bool) {
    if player == 0 {
        helmet(m, band, close)
    } else {
        cap(m, band, close)
    }
    headset(m, band, player == 0, close);
}

fn helmet(m: &mut Model, band: &mut Model, close: bool) {
    let head = bind(HEAD);
    let n = if close { 28 } else { 10 };
    // 耳の真上でえぐったつば。後頭部は厚い襟に当たらない高さまで下げる。
    m.surface(Surface::Shell);
    m.loft(
        0.,
        n,
        &[
            [1637., 98., 117., 6.],
            [1643., 104., 119., 6.],
            [1654., 106., 122., 5.],
            [1657., 106., 123., 5.],
            [1680., 106., 124., 4.],
            [1718., 98., 114., 4.],
            [1746., 82., 96., 4.],
            [1767., 55., 72., 8.],
            [1778., 27., 43., 9.],
            [1780., 11., 15., 9.],
        ],
        |mut p, a| {
            let color = if p.y < 1656. { PAD } else { STEEL };
            let open =
                (a.cos() * 31. + a.sin().powi(2) * 19.) * ((1720. - p.y) / 67.).clamp(0., 1.);
            p.y += open;
            let ridge = (0.4 - a.sin().abs()).max(0.) * 11.;
            p.y += ridge;
            (p, tint(color, 0.9 + 0.1 * (a * 4.).cos()), head)
        },
    );
    // 正面が琥珀色のゴーグル。額に上げ、眉と瞳を見せる。
    m.surface(Surface::Plain);
    let lens = |m: &mut Model, rim: bool| {
        let n = if close { 21 } else { 9 };
        m.grid(n, 5, false, |i, j| {
            let u = i as f32 / (n - 1) as f32 * 2. - 1.;
            let angle = u * if rim { 1.18 } else { 1.065 };
            let r = if rim { 0. } else { 3. };
            let bevel = (u.abs() - 0.72).max(0.) * 24.;
            let h = (if rim { 24. } else { 18. }) - bevel;
            let y = 1700. + (j as f32 * 0.5 - 1.) * h - 6. * u.abs()
                + 8. * (1. - u.abs() * 5.).max(0.) * (1. - 0.25 * j as f32);
            let z = 1. - (133. + r) * angle.cos() + 0.265 * (y - 1697.);
            let col = if rim {
                PAD
            } else {
                [
                    [113, 58, 21],
                    [211, 118, 31],
                    [140, 81, 29],
                    [80, 49, 26],
                    [245, 184, 86],
                ][j]
            };
            (
                Vec3::new((112. + r) * angle.sin(), y, z),
                tint(col, 1.0 + 0.16 * (u * 9.).sin()),
                head,
            )
        });
    };
    lens(m, true);
    lens(m, false);
    if !close {
        return;
    }
    m.surface(Surface::Shell);
    m.panel([0., 1741., -98.], [59., 40., 18., 9.], LINER, head);
    m.panel([0., 1744., -109.], [40., 26., 7., 6.], PAD, head);
    band.tab([0., 1744., -114.], [21., 6., 4.], CLOTH, head);
    for sign in [-1., 1.] {
        // 浅いリブと識別帯を頭頂から後ろへ回す。
        let s = sign;
        m.cord(
            &[
                [s * 46., 1725., -101., 4.],
                [s * 46., 1752., -73., 5.],
                [s * 44., 1772., -31., 5.],
                [s * 44., 1773., 39., 5.],
                [s * 47., 1753., 83., 5.],
                [s * 54., 1714., 103., 3.],
            ],
            LINER,
            head,
        );
        band.cord(
            &[
                [s * 63., 1721., -91., 5.],
                [s * 63., 1751., -51., 5.],
                [s * 64., 1764., 1., 5.],
                [s * 64., 1750., 64., 5.],
                [s * 63., 1713., 91., 5.],
            ],
            [169, 174, 186],
            head,
        );
        m.panel([s * 107., 1681., 0.], [11., 36., 96., 4.], PAD, head);
        m.panel([s * 108., 1688., -39.], [17., 41., 28., 5.], STEEL, head);
        for i in 0..4 {
            m.tab(
                [s * 114., 1684., -11. + i as f32 * 15.],
                [5., 13., 8.],
                JOINT,
                head,
            );
        }
    }
    m.panel([0., 1683., 122.], [95., 59., 22., 9.], PAD, head);
    m.panel([0., 1685., 134.], [81., 49., 9., 8.], STEEL, head);
    for i in [-1., 1.] {
        band.tab([i * 13., 1686., 140.], [15., 20., 3.], CLOTH, head);
    }
}

fn cap(m: &mut Model, band: &mut Model, close: bool) {
    let head = bind(HEAD);
    m.surface(Surface::Camo);
    m.loft(
        0.,
        if close { 24 } else { 10 },
        &[
            [1645., 93., 110., 6.],
            [1652., 96., 114., 6.],
            [1663., 96., 114., 6.],
            [1696., 97., 114., 8.],
            [1741., 91., 106., 8.],
            [1755., 79., 97., 8.],
            [1763., 62., 74., 6.],
            [1769., 30., 42., 6.],
            [1770., 9., 18., 6.],
        ],
        |mut p, a| {
            let b = ((1710. - p.y) / 58.).clamp(0., 1.);
            let c = if p.y < 1658. { tint(SAND, 0.69) } else { SAND };
            p.y += b * (26. * a.cos() + 9. * a.sin().powi(2));
            p.x += ((p.y - 1675.) / 90.).clamp(0., 1.) * 5.;
            (p, tint(c, 1. + 0.04 * (a * 6.).cos()), head)
        },
    );
    // つば表面の縁、芯、日陰側を同じ断面で描く。
    m.surface(Surface::Webbing);
    let brim = |t: f32, front: f32, depth: f32| {
        let h = 1679. - t * t * 15. - front * 6. + depth;
        Vec3::new(
            t * (85. + front * 4.),
            h,
            (-42. - 57. * (1. - t * t)).lerp(-102. - 65. * (1. - t * t), front),
        )
    };
    let steps = if close { 18 } else { 8 };
    m.grid(steps, 5, false, |i, j| {
        let u = i as f32 / (steps - 1) as f32 * 2. - 1.;
        let (z, h) = [(0., -4.), (1., -4.), (1., 0.), (0.98, 3.), (0., 3.)][j];
        (brim(u, z, h), if j < 2 { [63, 55, 40] } else { SAND }, head)
    });
    let base = [0., 1712., -106.];
    m.panel(base, [85., 52., 13., 6.], [78, 74, 53], head);
    band.tab([0., 1696., -114.], [60., 6., 3.], CLOTH, head);
    if !close {
        return;
    }
    for s in [-1., 1.] {
        let x = s * 11.;
        m.orient([x, 1717., -114.], Quat::from_rotation_z(-s * 0.56), |a| {
            a.tab([x, 1717., -115.], [28., 7., 3.], [221, 218, 178], head);
        });
        m.cord(
            &[
                [s * 49., 1674., -89., 1.7],
                [s * 51., 1735., -86., 2.],
                [s * 34., 1761., -72., 2.],
                [6., 1772., 0., 2.],
                [s * 40., 1761., 70., 2.],
                [s * 55., 1732., 92., 1.],
            ],
            [101, 87, 62],
            head,
        );
        m.cord(
            &[
                [s * 74., 1665., -53., 6.],
                [s * 75., 1643., -49., 6.],
                [s * 74., 1601., -37., 4.],
                [s * 78., 1589., -34., 1.],
            ],
            [40, 31, 26],
            head,
        );
    }
    let seam: Vec<_> = (0..15)
        .map(|k| brim(k as f32 / 7. - 1., 0.87, 3.).extend(1.4).to_array())
        .collect();
    m.cord(&seam, [115, 102, 68], head);
}

fn headset(m: &mut Model, band: &mut Model, blue: bool, close: bool) {
    let h = bind(HEAD);
    m.surface(Surface::Shell);
    let plate = if blue { [65, 80, 88] } else { [108, 104, 77] };
    for s in [-1., 1.] {
        let at = [s * 94., 1610., 5.];
        m.orient(at, Quat::from_rotation_y(-s * FRAC_PI_2), |m| {
            m.panel(at, [78., 92., 29., 20.], PAD, h);
            if close {
                m.panel([at[0], 1612., -9.], [70., 79., 16., 20.], plate, h);
                m.panel([at[0], 1612., -20.], [43., 56., 9., 12.], LINER, h);
                for n in [-1., 1.] {
                    m.tab([at[0] + n * 15., 1611., -24.], [4., 24., 4.], JOINT, h);
                }
            }
        });
        if !close {
            continue;
        }
        band.tab([s * 124., 1611., 4.], [3., 8., 22.], CLOTH, h);
        m.cord(
            &[
                [s * 94., 1680., 12., 7.],
                [s * 100., 1655., 12., 7.],
                [s * 110., 1646., 4., 6.],
                [s * 117., 1635., 4., 5.],
            ],
            LINER,
            h,
        );
        if blue {
            m.cord(
                &[
                    [s * 96., 1590., -20., 6.],
                    [s * 65., 1542., -42., 6.],
                    [s * 44., 1520., -68., 6.],
                    [s * 28., 1510., -72., 4.],
                ],
                PAD,
                h,
            );
        }
    }
    if !close {
        return;
    }
    // 片側のマイクは頬に沿わせて頭部の向きを追従させる。
    let s = if blue { 1. } else { -1. };
    m.cord(
        &[
            [s * 114., 1594., -16., 4.],
            [s * 109., 1575., -44., 4.],
            [s * 85., 1557., -87., 3.2],
            [s * 53., 1551., -104., 3.],
            [s * 32., 1550., -111., 3.6],
        ],
        PAD,
        h,
    );
    m.panel([s * 33., 1550., -110.], [29., 16., 15., 6.], PAD, h);
    m.tab([s * 37., 1550., -118.], [9., 6., 2.], JOINT, h);
}
