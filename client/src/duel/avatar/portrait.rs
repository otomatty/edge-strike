//! 頭巾は後頭部から首まで一枚の布。警備兵は防塵ゴーグル、工兵は目出しの開口を合わせる。
use super::{geometry::*, rig::*};
use bevy::prelude::*;

// 高さ・左右と前後の半径・断面の中心。襟の中から顎の下を通って頭頂へ絞り込む。
const HOOD: &[[f32; 4]] = &[
    [1419., 77., 77., 6.],
    [1465., 68., 68., 10.],
    [1484., 65., 72., 6.],
    [1497., 62., 80., -5.],
    [1507., 61., 86., -12.],
    [1522., 66., 89., -13.],
    [1542., 74., 92., -10.],
    [1568., 82., 97., -5.],
    [1593., 87., 99., 0.],
    [1608., 88., 99., 2.],
    [1620., 88., 98., 4.],
    [1631., 88., 97., 5.],
    [1649., 89., 103., 5.],
    [1675., 90., 107., 6.],
    [1718., 80., 93., 8.],
    [1745., 47., 56., 9.],
];

fn falloff(x: f32, width: f32) -> f32 {
    (-(x / width).powi(2)).exp()
}

fn section(y: f32) -> Vec3 {
    let k = HOOD.partition_point(|r| r[0] < y).clamp(1, HOOD.len() - 1);
    let a = Vec4::from(HOOD[k - 1]);
    let b = Vec4::from(HOOD[k]);
    a.lerp(b, (y - a.x) / (b.x - a.x)).yzw()
}

// 目元の窪みと鼻から顎に渡した布の張りを、覆面・縁取り・縫い目で共有する。
fn relief(x: f32, y: f32) -> f32 {
    let eye = falloff(x.abs() - 34., 23.) * falloff(y - 1631., 13.);
    let bridge = 15. * falloff(x, 15.) * falloff(y - 1615., 28.);
    let nose = 18. * falloff(x, 26.) * falloff(y - 1589., 25.);
    let jaw = 8. * falloff(x, 38.) * falloff(y - 1550., 34.);
    4. * eye - bridge - nose - jaw
}

fn front(x: f32, y: f32, lift: f32) -> Vec3 {
    let r = section(y);
    let z = r.z - r.y * (1. - (x / r.x).powi(2)).max(0.).sqrt();
    Vec3::new(x, y, z + relief(x, y) - lift)
}

// マスク表面と縫い目に同じ変位を与え、横から見ても糸が浮かないようにする。
fn drape(a: f32, y: f32, guard: bool) -> (Vec3, f32) {
    let (sin, cos) = a.sin_cos();

    let r = section(y);
    // 耳の付け根から斜めに走るしわ。工兵は顎の下に生地を多く残す。
    let reach = if guard {
        sin.abs().powi(2)
    } else {
        1. - 0.52 * cos.max(0.).powi(6)
    };
    let loose = reach * falloff(y - 1558., 50.);
    let t = y - (30. + 5. * (y * 0.07).cos()) * sin.abs() + 8. * (a * 2.).sin();
    let fold = loose * ((t * 0.21).sin() + 0.49 * (t * 0.42 + 0.6).sin());
    let mut p = Vec3::new((r.x + 2.8 * fold) * sin, y, r.z - (r.y + 3.8 * fold) * cos);
    if cos > 0. {
        p.z += relief(p.x, y);
    }
    let shade =
        0.96 + fold * 0.29 - 0.23 * falloff(y - 1494., 20.) - 0.22 * falloff(y - 1656., 20.)
            + 0.06 * (5. * a).cos();

    (p, shade)
}

pub(super) fn sculpt(body: &mut Model, player: usize, close: bool) {
    let guard = player == 0;
    body.surface(Surface::Knit);
    let mut rows = Vec::new();
    for (i, &[y, ..]) in HOOD.iter().enumerate() {
        if close && (1497. ..=1620.).contains(&y) {
            let previous = HOOD[i - 1][0];
            for j in 1..4 {
                rows.push(previous.lerp(y, j as f32 / 4.));
            }
        }
        // 遠景でも目の高さ (1631 mm) は残す。上下の断面だけだと布が目を横切る。
        if close || !matches!(i, 1 | 3 | 6 | 9) {
            rows.push(y);
        }
    }
    let sides = if close { 40 } else { 16 };
    let cloth = if guard { [45, 53, 58] } else { [49, 47, 43] };
    body.grid(sides, rows.len(), true, |i, j| {
        let a = i as f32 * std::f32::consts::TAU / sides as f32;
        let y = rows[j];
        let (mut p, shade) = drape(a, y, guard);
        if !guard && !close {
            p.z += 4.5 * falloff(y - 1633., 14.) * a.cos().max(0.);
        }
        let skin = if y >= 1507. {
            bind(HEAD)
        } else {
            mix(CHEST, HEAD, (y - 1430.) / 77.)
        };
        (p, tint(cloth, shade), skin)
    });
    if guard {
        if close {
            filter(body);
            chin(body);
        }
    } else {
        opening(body, close);
        if close {
            stitching(body);
        }
    }
}

// 顎当ての左右をヘッドセットのストラップに重ねる。
fn chin(m: &mut Model) {
    let h = bind(HEAD);
    m.surface(Surface::Knit);
    m.grid(17, 7, false, |i, j| {
        let u = i as f32 / 8. - 1.;
        let v = j as f32 / 6.;
        let x = (38. + v * 5.) * u;
        let y = 1500. + 12. * u * u + v * (23. - u.abs() * 5.);
        let lip = (1. - u.powi(4)) * (v * std::f32::consts::PI).sin();
        let p = front(x, y, 4. + lip * 7.);
        let c = if j == 1 || j == 5 {
            [78, 84, 83]
        } else {
            [32, 39, 41]
        };
        (p, c, h)
    });
}

// 三枚はぎの鼻当て。斜めに取った縁を頬に沿わせ、中央に通気孔を並べる。
fn filter(m: &mut Model) {
    let h = bind(HEAD);
    let panel = |u: f32, v: f32| {
        let x = u * (25. + 19. * (v * 2.3).sin());
        let y = (1515. + v * 100.) + u.abs() * (8. - 32. * v);
        front(x, y, 4.2 + 3. * (1. - u * u))
    };
    m.grid(21, 16, false, |i, j| {
        let u = i as f32 * 0.1 - 1.;
        let v = j as f32 / 15.;
        let c = if i == 0 || i == 20 || j == 0 {
            [24, 30, 34]
        } else {
            [54, 63, 67]
        };
        (
            panel(u, v),
            tint(c, 0.8 + 0.25 * v + 0.1 * (u * 6.).cos()),
            h,
        )
    });
    for s in [-1., 1.] {
        let piping: Vec<_> = (0..=12)
            .map(|k| panel(s * 0.96, k as f32 / 12.).extend(1.55).to_array())
            .collect();
        m.cord(&piping, [82, 89, 88], h);
        let cheek: Vec<_> = (0..=8)
            .map(|k| {
                let t = k as f32 / 8.;
                front(s * (39. + t * 39.), 1558. + 23. * t, 3.)
                    .extend(1.4)
                    .to_array()
            })
            .collect();
        m.cord(&cheek, [79, 87, 86], h);
    }
    m.surface(Surface::Plain);
    for row in 0_i32..7 {
        let half = 3 + (3 - (row - 3).abs()) / 2;
        for col in -half..=half {
            let u = (col as f32 + (row % 2) as f32 * 0.5) * 0.153;
            let v = 0.253 + row as f32 * 0.066;
            m.grid(3, 3, false, |i, j| {
                let dx = (i as f32 - 1.) * if j == 1 { 0.046 } else { 0.026 };
                let p = panel(u + dx, v + 0.018 * (j as f32 - 1.)) - Vec3::Z;
                let color = if j == 0 { [69, 76, 76] } else { [13, 18, 20] };
                (p, color, h)
            });
        }
    }
}

// 目出し穴を鼻筋だけ持ち上げる。目尻へ行くほど細くし、縁は頬より一段高くする。
fn slit(u: f32, v: f32) -> Vec3 {
    let x = u * 67.;
    let round = (1. - u.powi(6)).max(0.).sqrt();
    let brow = 1651. - 5. * falloff(x, 25.);
    let nose = 1616. + 8. * falloff(x, 16.) + 4. * u * u;
    let y = 1634_f32.lerp(nose.lerp(brow, v), round);
    front(x, y, 2.7)
}

fn opening(m: &mut Model, close: bool) {
    let h = bind(HEAD);
    m.surface(Surface::Plain);
    let (cols, rows) = if close { (33, 9) } else { (15, 5) };
    m.grid(cols, rows, false, |i, j| {
        let u = (2. * i as f32 / (cols - 1) as f32 - 1.) * 0.998;
        let v = j as f32 / (rows - 1) as f32;
        let mut p = slit(u, v);
        if !close && (i == 0 || i == cols - 1 || j == 0 || j == rows - 1) {
            p.z += 6.;
        }
        let socket = falloff(p.x.abs() - 35., 23.) * falloff(p.y - 1635., 11.);
        let light = (1. - u.powi(4)) * (1. - (v * 2. - 1.).powi(4));
        let skin = if close {
            [184, 126, 89]
        } else {
            [161, 107, 76]
        };
        (p, tint(skin, 0.38 + 0.49 * light - 0.35 * socket), h)
    });
    for s in [-1., 1.] {
        if !close {
            m.grid(5, 2, false, |i, j| {
                let t = i as f32 * 0.5 - 1.;
                let x = s * 34. + 21. * t;
                let y = 1626. + 3. * s * t + j as f32 * (13. - 5. * t * t);
                (front(x, y, 6.5), [42, 32, 28], h)
            });
        } else {
            eye(m, s);
        }
    }
    if close {
        m.surface(Surface::Knit);
        for v in [0., 1.] {
            let edge: Vec<_> = (-20..=20)
                .map(|i| {
                    let p = slit(i as f32 / 20., v) - Vec3::Z * 1.6;
                    p.extend(3.25).to_array()
                })
                .collect();
            m.cord(&edge, [28, 29, 26], h);
            let seam: Vec<_> = (-18..=18)
                .map(|i| {
                    let p = slit(i as f32 / 20., v);
                    front(
                        p.x,
                        p.y + (v - 0.5) * 12.,
                        2.3 - (i as f32 / 18.).powi(8) * 4.,
                    )
                    .extend(1.05)
                    .to_array()
                })
                .collect();
            m.cord(&seam, [77, 73, 60], h);
        }
    }
}

// 鼻下の合わせ目と、頬に沿って斜めに切り替えた布の縁。
fn stitching(m: &mut Model) {
    let h = bind(HEAD);
    m.surface(Surface::Knit);
    let stitch = |a: f32, y: f32| {
        let (p, _) = drape(a, y, false);
        let offset = Vec3::new(a.sin(), 0., -a.cos()) * 0.68;
        (p + offset).extend(1.03).to_array()
    };
    let seam: Vec<_> = (0..=28)
        .map(|i| stitch(0., 1508. + 4. * i as f32))
        .collect();
    m.cord(&seam, [68, 66, 60], h);
    for s in [-1., 1.] {
        let seam: Vec<_> = (0..=22)
            .map(|i| {
                let t = i as f32 / 22.;
                stitch(
                    s * (0.43 + 0.86 * t),
                    1515. + 64. * t + 12. * (t * 3.).sin(),
                )
            })
            .collect();
        m.cord(&seam, [67, 64, 56], h);
    }
}

fn eye(m: &mut Model, s: f32) {
    let head = bind(EYES);
    let dark = [21, 18, 16];
    let center = 34.;
    // 杏仁形の白目に合わせ、虹彩の上下をまぶたで切り取る。
    let position = |u: f32, v: f32| {
        let h = 1. - u * u;
        let x = s * center + u * 17.6;
        let y = 1630. + u * s * 2.05 + v * h * if v > 0. { 5.5 } else { 3.9 };
        front(x, y, 4.3 + 3.5 * h * (1. - v * v))
    };
    m.grid(17, 6, false, |i, j| {
        let v = j as f32 / 2.5 - 1.;
        // 両端の幅をわずかに残して、面積ゼロの三角形を作らない。
        let p = position((i as f32 / 8. - 1.) * 0.995, v);
        (
            p,
            if v > 0.45 {
                [139, 115, 98]
            } else {
                [189, 175, 155]
            },
            head,
        )
    });
    let iris = [92, 61, 34];
    for (radius, color, depth) in [
        (7.46, dark, 0.65),
        (6.45, iris, 0.94),
        (4.93, [20, 19, 18], 1.32),
    ] {
        m.grid(13, 5, false, |i, j| {
            let u = (i as f32 / 6. - 1.) * 0.995;
            let scale = radius * (1. - u * u).max(0.).sqrt();
            let v = (0.45 - scale)
                .max(-3.9)
                .lerp((0.45 + scale).min(5.5), j as f32 / 4.);
            let p = position(
                (u * radius - s * 0.8) / 17.6,
                v / if v > 0. { 5.5 } else { 3.9 },
            );
            (p - Vec3::Z * depth, color, head)
        });
    }
    let glint = position(-0.14, 0.48) - Vec3::Z * 1.96;
    m.oval(glint.to_array(), [1.24, 1.35, 1.1], [255, 255, 244], head);
    for high in [false, true] {
        let line: Vec<_> = (-6..=6)
            .map(|n| {
                let u = n as f32 / 6.;
                let p = position(u, if high { 1. } else { -1. });
                [
                    p.x,
                    p.y,
                    p.z - 0.3,
                    if high { 1.5 + 0.5 * u * s } else { 0.56 },
                ]
            })
            .collect();
        m.cord(&line, if high { dark } else { [94, 59, 43] }, head);
    }
    // 眉と瞼の影を頭に固定し、まばたきで覆面や眉が潰れないようにする。
    let line = |x, y, r| front(s * x, y, 4.4).extend(r).to_array();
    m.cord(
        &[
            line(13., 1640., 0.7),
            line(23., 1641., 3.4),
            line(35., 1644., 3.7),
            line(46., 1646., 2.7),
            line(55., 1645., 1.6),
            line(61., 1642., 0.4),
        ],
        [45, 31, 24],
        bind(HEAD),
    );
    m.cord(
        &[
            line(20., 1623., 0.3),
            line(30., 1621., 0.65),
            line(38., 1621., 0.54),
            line(50., 1626., 0.24),
        ],
        [95, 63, 44],
        bind(HEAD),
    );
}
