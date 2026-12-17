//! 防塵ゴーグル付きの軽量ヘルメットと、布カバーを掛けた工兵用ヘルメット。
mod goggles;

use super::*;
use std::f32::consts::FRAC_PI_2;

const PAD: Ink = [25, 30, 32];
const JOINT: Ink = [106, 115, 112];
const LINER: Ink = [46, 54, 56];
const STEEL: Ink = [68, 84, 91];
const SAND: Ink = [147, 133, 92];

pub(super) fn equip(m: &mut Model, band: &mut Model, player: usize, close: bool) {
    let guard = player == 0;
    helmet(m, band, guard, close);
    if guard {
        goggles::fit(m, close);
    }
    headset(m, band, guard, close);
}

fn helmet(m: &mut Model, band: &mut Model, guard: bool, close: bool) {
    let head = bind(HEAD);
    let color = if guard { STEEL } else { SAND };
    let n = if close { 36 } else { 10 };
    // 側頭部を削ってイヤーカップの上に逃がし、後頭部は首まで下げる。
    m.surface(if guard { Surface::Shell } else { Surface::Camo });
    let edge = |a: f32| {
        let rise = (if guard { 31. } else { 26. }) * a.cos();
        rise + 18. * a.sin().powi(4) - if guard { 0. } else { 6. }
    };
    m.loft(
        0.,
        n,
        &[
            [1636., 90., 103., 6.],
            [1633., 99., 120., 4.],
            [1640., 105., 124., 4.],
            [1651., 106., 125., 4.],
            [1684., 104., 118., 6.],
            [1717., 97., 111., 7.],
            [1745., 82., 94., 8.],
            [1765., 55., 70., 9.],
            [1776., 28., 41., 9.],
            [1778., 9., 15., 9.],
        ],
        |mut p, a| {
            let col = if p.y <= 1633. { PAD } else { color };
            let factor = ((1720. - p.y) / 69.).clamp(0., 1.);
            let panel = (a * 8.).cos();
            p.y += edge(a) * factor;
            if guard {
                let ridge = ((0.66 - a.sin().abs()) * 4.).clamp(0., 1.)
                    * (1. - factor)
                    * ((1764. - p.y) / 24.).clamp(0., 1.);
                p.y += 4. * ridge;
                p.z -= 3. * ridge * a.cos();
            } else {
                p.y -= 6. * (1. - factor);
                p.x += 1.4 * panel * a.sin();
                p.z -= 2. * panel * a.cos();
            }
            (p, tint(col, 0.92 + 0.07 * panel), head)
        },
    );
    if !close {
        return;
    }
    // 防振ゴムの下端を太くし、側面レールにつなげる。
    m.surface(Surface::Webbing);
    m.grid(n, 4, true, |i, j| {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        let (rx, rz, y) = [
            (102., 122., 1634.),
            (109., 128., 1635.),
            (110., 129., 1643.),
            (102., 122., 1646.),
        ][j];
        let ink = if guard { LINER } else { [82, 74, 57] };
        (
            Vec3::new(rx * a.sin(), y + edge(a), 4. - rz * a.cos()),
            tint(ink, if j == 0 { 0.44 } else { 1. }),
            head,
        )
    });
    if guard {
        hard_mount(m, band);
    } else {
        cover(m, band);
    }
    m.surface(Surface::Shell);
    for s in [-1., 1.] {
        // レールは殻の曲率に沿わせ、留め具の間に溝を残す。
        let pos = [s * 101., 1685., 6.];
        m.orient(pos, Quat::from_rotation_y(-s * FRAC_PI_2), |m| {
            m.panel(pos, [122., 32., 12., 8.], PAD, head);
            m.panel(
                [pos[0], 1686., -2.],
                [109., 22., 11., 6.],
                tint(color, 0.83),
                head,
            );
            for i in 0..5 {
                m.tab(
                    [pos[0] + i as f32 * 14. - 28., 1684., -8.],
                    [9., 9., 4.],
                    PAD,
                    head,
                );
            }
            for d in [-1., 1.] {
                m.tab([pos[0] + d * 43., 1686., -8.], [6., 7., 4.], JOINT, head);
            }
        });
    }
    m.panel([0., 1670., 122.], [92., 55., 18., 9.], PAD, head);
    m.panel(
        [0., 1671., 132.],
        [78., 45., 8., 7.],
        tint(color, 0.83),
        head,
    );
    for i in [-1., 1.] {
        band.tab([i * 13., 1672., 137.], [15., 14., 3.], CLOTH, head);
    }
}

// 警備兵の前額には着脱式の取付座と二本の保持コード。
fn hard_mount(m: &mut Model, band: &mut Model) {
    let head = bind(HEAD);
    m.surface(Surface::Shell);
    let base = [0., 1714., -109.];
    m.orient(base, Quat::from_rotation_x(0.46), |m| {
        m.panel(base, [67., 69., 15., 14.], PAD, head);
        m.panel([0., 1714., -118.], [56., 58., 8., 10.], STEEL, head);
        m.panel([0., 1714., -124.], [36., 39., 10., 5.], PAD, head);
        m.tab([0., 1712., -130.], [18., 22., 3.], LINER, head);
        for k in 0..3 {
            m.tab([0., 1707. + k as f32 * 6., -132.], [14., 3., 2.], PAD, head);
        }
        m.tab([0., 1731., -128.], [24., 3., 4.], JOINT, head);
        for s in [-1., 1.] {
            m.tab([s * 15., 1712., -131.], [5., 32., 6.], JOINT, head);
            m.tab([s * 22., 1696., -123.], [4., 4., 3.], PAD, head);
        }
    });
    band.orient(base, Quat::from_rotation_x(0.46), |b| {
        b.tab([0., 1692., -123.], [19., 4., 3.], CLOTH, head);
    });
    for s in [-1., 1.] {
        m.cord(
            &[
                [s * 28., 1707., -118., 3.],
                [s * 54., 1700., -101., 3.3],
                [s * 76., 1691., -84., 3.],
                [s * 103., 1689., -45., 3.],
            ],
            PAD,
            head,
        );
        // ヘルメット側面に縫い付けた面ファスナー。最外周だけ殻に沈める。
        m.surface(Surface::Webbing);
        m.grid(17, 5, false, |i, j| {
            let a = s * 1.69 + (i as f32 - 8.) * 0.059;
            let (rx, rz, y) = [
                (98., 110., 1702.),
                (103., 117., 1705.),
                (100., 114., 1717.),
                (93., 105., 1730.),
                (87., 99., 1733.),
            ][j];
            let tucked = i == 0 || i == 16;
            let depth = if tucked { 0.94 } else { 1. };
            let p = Vec3::new(rx * depth * a.sin(), y, 7. - rz * depth * a.cos());
            let shade = if tucked || j == 0 || j == 4 { 0.56 } else { 1. };
            let ink = if matches!(i, 7 | 9) && j == 2 {
                [119, 126, 118]
            } else {
                [48, 57, 58]
            };
            (p, tint(ink, shade), head)
        });
        m.surface(Surface::Shell);
    }
}

// 工兵の迷彩カバーを締める平ゴムと、縫い合わせの盛り上がり。
fn cover(m: &mut Model, band: &mut Model) {
    let h = bind(HEAD);
    m.surface(Surface::Webbing);
    m.loft(
        0.,
        36,
        &[
            [1666., 104., 117., 4.],
            [1668., 108., 122., 4.],
            [1686., 106., 119., 5.],
            [1688., 102., 114., 5.],
        ],
        |mut p, a| {
            p.y += 14. * a.cos() + 5. * a.sin();
            p.z -= 4. * a.cos().max(0.);
            (p, tint([83, 73, 52], 0.89 + 0.1 * (a * 9.).cos()), h)
        },
    );
    for s in [-1., 1.] {
        m.cord(
            &[
                [s * 48., 1665., -108., 2.],
                [s * 49., 1709., -92., 2.5],
                [s * 42., 1741., -73., 2.5],
                [s * 25., 1766., -38., 2.2],
                [s * 24., 1772., 11., 2.],
                [s * 29., 1764., 62., 2.],
                [s * 45., 1733., 95., 2.],
                [s * 49., 1670., 115., 2.],
            ],
            [85, 77, 55],
            h,
        );
        let anchor = [s * 49., 1683., -104.];
        m.orient(anchor, Quat::from_rotation_y(-s * 0.54), |m| {
            m.panel(anchor, [14., 38., 10., 2.], tint(SAND, 0.85), h);
            m.tab([s * 49., 1683., -112.], [7., 16., 5.], PAD, h);
        });
    }
    let center = [-3., 1691., -120.];
    m.panel(center, [49., 32., 10., 5.], [49, 48, 38], h);
    band.tab([-4., 1692., -126.], [31., 7., 4.], CLOTH, h);
}

fn headset(m: &mut Model, band: &mut Model, blue: bool, close: bool) {
    let h = bind(HEAD);
    m.surface(Surface::Shell);
    let plate = if blue { [65, 80, 88] } else { [108, 104, 77] };
    for s in [-1., 1.] {
        let at = [s * 92., 1605., 8.];
        m.orient(at, Quat::from_rotation_y(-s * FRAC_PI_2), |m| {
            m.panel(at, [75., 88., 28., 19.], PAD, h);
            if close {
                m.panel([at[0], 1607., -5.], [70., 79., 16., 20.], plate, h);
                m.panel([at[0], 1607., -16.], [43., 56., 9., 12.], LINER, h);
                for n in [-1., 1.] {
                    m.tab([at[0] + n * 15., 1607., -20.], [4., 24., 4.], JOINT, h);
                }
            }
        });
        if !close {
            continue;
        }
        band.tab([s * 123., 1607., 7.], [3., 8., 22.], CLOTH, h);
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
            // 頬の両脇から顎のパッドまで、分岐と留め具を含めてつなぐ。
            let strap = [
                [s * 93., 1592., -13., 6.],
                [s * 86., 1571., -42., 7.],
                [s * 75., 1548., -61., 7.5],
                [s * 53., 1524., -84., 7.],
                [s * 33., 1514., -99., 7.],
                [s * 19., 1513., -102., 6.],
            ];
            m.cord(&strap, PAD, h);
            m.cord(
                &[
                    [s * 91., 1576., 32., 6.],
                    [s * 86., 1548., -1., 7.],
                    [s * 78., 1537., -41., 6.],
                    [s * 69., 1543., -64., 5.],
                ],
                LINER,
                h,
            );
            let snap = [s * 73., 1544., -64.];
            m.orient(
                snap,
                Quat::from_rotation_y(-s * 1.1) * Quat::from_rotation_z(-s * 0.7),
                |m| {
                    m.panel(snap, [26., 24., 10., 4.], PAD, h);
                    m.tab([snap[0], 1544., -70.], [14., 7., 3.], JOINT, h);
                },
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
            [s * 86., 1557., -94., 3.2],
            [s * 57., 1553., -116., 3.],
            [s * 41., 1555., -122., 3.6],
        ],
        PAD,
        h,
    );
    m.panel([s * 42., 1555., -122.], [29., 16., 15., 6.], PAD, h);
    m.tab([s * 45., 1555., -130.], [9., 6., 2.], JOINT, h);
}
