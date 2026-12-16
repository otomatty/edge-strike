//! 顔を覆う装備を使わず、輪郭、頬、目元、髪のシルエットで二人を描き分ける。
use super::{geometry::*, rig::*};
use bevy::prelude::*;

const FACE: &[[f32; 4]] = &[
    [1501., 15., 23., -53.],
    [1507., 31., 36., -52.],
    [1516., 43., 48., -47.],
    [1526., 52., 56., -37.],
    [1539., 60., 65., -26.],
    [1549., 65., 69., -21.],
    [1560., 69., 73., -16.],
    [1571., 73., 77., -11.],
    [1578., 75., 80., -8.],
    [1583., 77., 82., -6.],
    [1589., 79., 83., -5.],
    [1594., 80., 84., -4.],
    [1604., 82., 87., -1.],
    [1617., 83., 90., 4.],
    [1627., 83., 92., 5.],
    [1636., 83., 93., 5.],
    [1646., 83., 94., 5.],
    [1655., 84., 98., 6.],
    [1670., 85., 100., 7.],
    [1694., 84., 96., 8.],
    [1716., 75., 88., 8.],
    [1734., 61., 76., 8.],
    [1750., 39., 49., 5.],
    [1758., 12., 15., 6.],
];

struct Face {
    tied: bool,
    skin: Ink,
    hair: Ink,
    lips: Ink,
}

fn falloff(x: f32, width: f32) -> f32 {
    (-(x / width).powi(2)).exp()
}

impl Face {
    fn section(&self, y: f32) -> Vec3 {
        let i = FACE.partition_point(|r| r[0] < y).clamp(1, FACE.len() - 1);
        let a = Vec4::from(FACE[i - 1]);
        let b = Vec4::from(FACE[i]);
        let mut radii = a.lerp(b, ((y - a.x) / (b.x - a.x)).clamp(0., 1.)).yzw();
        if !self.tied {
            radii.x += 8. * falloff(y - 1540., 34.) + 2.;
        }
        radii
    }

    // 肌、まぶた、口元の形状は同じ曲面に沿わせる。
    fn relief(&self, x: f32, y: f32) -> f32 {
        let eye = falloff(x.abs() - 34., 21.) * falloff(y - 1631., 13.);
        let cheek = falloff(x.abs() - 43., 23.) * falloff(y - 1601., 19.);
        let nose =
            (if self.tied { 16.5 } else { 20. }) * falloff(y - 1592., 13.5) * falloff(x, 14.)
                + 13. * falloff(y - 1610., 26.) * falloff(x, 10.)
                + 7.5 * falloff(y - 1585., 7.5) * falloff(x.abs() - 12., 9.);
        3.4 * eye - 6.5 * cheek - nose - 3. * falloff(x, 28.) * falloff(y - 1552., 13.)
    }

    fn front(&self, x: f32, y: f32) -> f32 {
        let r = self.section(y);
        r.z - r.y * (1. - (x / r.x).powi(2)).max(0.).sqrt() + self.relief(x, y)
    }

    fn head(&self, m: &mut Model, close: bool) {
        let head = bind(HEAD);
        m.solid(
            0.,
            12,
            &[
                [1420., 68., 70., 9.],
                [1494., 57., 61., 10.],
                [1554., 52., 55., 20.],
            ],
            tint(self.skin, 0.77),
            mix(CHEST, HEAD, 0.36),
        );
        // 遠景でも鼻筋、目のくぼみ、あご、髪の生え際は残す。
        let rings: Vec<_> = FACE
            .iter()
            .enumerate()
            .filter(|(i, _)| close || matches!(i, 1 | 4 | 7 | 10 | 13 | 15 | 17 | 19 | 21))
            .map(|(_, &[y, ..])| {
                let r = self.section(y);
                [y, r.x, r.y, r.z]
            })
            .collect();
        m.loft(0., if close { 72 } else { 16 }, &rings, |mut p, a| {
            let x = p.x.abs();
            let y = p.y;
            let mut shade = 0.97;
            let mut skin = self.skin;
            if a.cos() > 0. {
                p.z += self.relief(x, y);
                shade += 0.055 * falloff(y - 1595., 25.);
                shade -= (if close { 0.26 } else { 0.66 })
                    * falloff(x - 35., 28.)
                    * falloff(y - 1638., 13.);
                shade -= 0.076 * falloff(x, 18.) * falloff(y - 1577., 6.);
                let cheek = falloff(x - 42., 22.) * falloff(y - 1595., 22.);
                skin[1] -= (cheek * 13.) as u8;
                skin[2] -= (cheek * 8.) as u8;
            }
            if !self.tied {
                let jaw = (1542. + 0.008 * x * x - y) / 16.;
                let chin = 0.35 * falloff(x, 17.) * falloff(y - 1532., 14.);
                let beard = (jaw + chin + 0.2).clamp(0., 1.);
                skin = std::array::from_fn(|i| {
                    (skin[i] as f32).lerp(self.hair[i] as f32, beard * 0.81) as u8
                });
            }
            (p, tint(skin, shade), head)
        });
        if !close {
            return;
        }
        for s in [-1., 1.] {
            let x = if self.tied { 81. } else { 85. };
            m.oval(
                [s * x, 1607., 5.],
                [15., 29., 16.],
                tint(self.skin, 0.90),
                head,
            );
            m.oval(
                [s * (x + 6.), 1606., -6.],
                [8., 17., 7.],
                tint(self.skin, 0.64),
                head,
            );
            if self.tied {
                m.oval(
                    [s * (x + 6.), 1586., 0.],
                    [5., 5., 6.],
                    [234, 188, 94],
                    head,
                );
            }
            self.eye(m, s);
            let nose = |x: f32, y: f32, r: f32| [s * x, y, self.front(x, y) - 0.9, r];
            m.cord(
                &[
                    nose(5., 1581., 0.4),
                    nose(9., 1582., 1.25),
                    nose(13., 1584., 0.7),
                ],
                tint(self.skin, 0.39),
                head,
            );
        }
        self.mouth(m);
    }

    fn eye(&self, m: &mut Model, s: f32) {
        let head = bind(EYES);
        let dark = tint(self.hair, 0.47);
        let center = 34.;
        // 杏仁形の白目に合わせ、虹彩の上下をまぶたで切り取る。
        let position = |u: f32, v: f32| {
            let h = 1. - u * u;
            let x = s * center + u * if self.tied { 18.1 } else { 17.7 };
            let y = 1630. + u * s * 1.45 + v * h * if v > 0. { 7.4 } else { 5.2 };
            Vec3::new(x, y, self.front(x, y) - 2.0 - 4. * h * (1. - v * v))
        };
        m.grid(17, 6, false, |i, j| {
            let v = j as f32 / 2.5 - 1.;
            // 両端の幅をわずかに残して、面積ゼロの三角形を作らない。
            let p = position((i as f32 / 8. - 1.) * 0.995, v);
            (
                p,
                if v > 0.45 {
                    [176, 162, 145]
                } else {
                    [210, 199, 180]
                },
                head,
            )
        });
        let iris = if self.tied {
            [83, 53, 31]
        } else {
            [58, 78, 79]
        };
        for (radius, color, depth) in [
            (7.46, dark, 0.65),
            (6.45, iris, 0.94),
            (4.93, [20, 19, 18], 1.32),
        ] {
            m.grid(13, 5, false, |i, j| {
                let u = (i as f32 / 6. - 1.) * 0.995;
                let scale = radius * (1. - u * u).max(0.).sqrt();
                let v = (0.45 - scale)
                    .max(-4.9)
                    .lerp((0.45 + scale).min(6.3), j as f32 / 4.);
                let p = position(
                    (u * radius - s * 0.8) / 17.6,
                    v / if v > 0. { 6.3 } else { 4.9 },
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
                        if high {
                            (if self.tied { 1.5 } else { 1.14 }) + 0.57 * u * s
                        } else {
                            0.56
                        },
                    ]
                })
                .collect();
            m.cord(&line, if high { dark } else { tint(self.skin, 0.62) }, head);
        }
        let mut brow = Vec::new();
        for (x, y, r) in [
            (12., 1649., 1.),
            (21., 1649., 3.3),
            (33., 1651., 3.6),
            (43., 1653., 3.),
            (51., 1651., 2.),
            (60., 1646., 0.42),
        ] {
            let y = if self.tied {
                y + 1. + 0.001 * (x - 15.) * (x - 15.)
            } else {
                y - 2.
            };
            brow.push([
                s * x,
                y,
                self.front(x, y) - 1.6,
                if self.tied { r } else { r * 1.25 },
            ]);
        }
        m.cord(&brow, self.hair, bind(HEAD));
    }

    fn mouth(&self, m: &mut Model) {
        let head = bind(HEAD);
        m.grid(25, 7, false, |i, j| {
            let u = (i as f32 / 12. - 1.) * 0.995;
            let x = u * if self.tied { 26. } else { 28. };
            let f = 1. - u * u;
            let v = j as f32 / 3. - 1.;
            let smile = if self.tied {
                4.35 * u * u - 1.1 * u
            } else {
                2.1 * u * u
            };
            let y = 1550.
                + smile
                + v * f
                    * (if v > 0. {
                        4.5 + 1.5 * falloff(x.abs() - 6., 5.)
                    } else {
                        7.
                    })
                    * if self.tied { 1. } else { 0.78 };
            let p = Vec3::new(x, y, self.front(x, y) - 1.3 - 2.5 * f * (1. - v * v));
            (
                p,
                tint(self.lips, [0.95, 1.1, 0.96, 0.43, 0.71, 0.87, 0.92][j]),
                head,
            )
        });
    }
}

pub(super) fn sculpt(body: &mut Model, team: &mut Model, player: usize, close: bool) {
    let face = if player == 0 {
        Face {
            tied: false,
            skin: [228, 166, 125],
            hair: [61, 39, 32],
            lips: [151, 95, 77],
        }
    } else {
        Face {
            tied: true,
            skin: [187, 119, 79],
            hair: [38, 29, 39],
            lips: [151, 74, 67],
        }
    };
    face.head(body, close);
    face.hair(body, team, close);
}

impl Face {
    fn hair(&self, m: &mut Model, team: &mut Model, close: bool) {
        let head = bind(HEAD);
        let (sides, rows) = if close { (60, 11) } else { (12, 5) };
        let hairline = |a: f32| {
            let c = a.cos();
            1620.
                + 58. * c
                + 12. * c.max(0.).powi(3)
                + if self.tied {
                    4. * (3. * a).sin()
                } else {
                    15. * a.sin() - 16. * falloff(a.sin() + 0.26, 0.19)
                }
        };
        // 額から後頭部に回り込む生え際。背面の首の上で細くする。
        let strand = |a: f32, t: f32| {
            let bottom = hairline(a);
            let rise = if self.tied { 21. } else { 23. };
            let y = bottom + (1756. - bottom) * t;
            let r = self.section(y);
            let wave = 1.6 * (a * 21. + t * 6.).sin();
            let shift = if self.tied {
                Vec2::new(3., 11.)
            } else {
                Vec2::new(-12., -10.)
            } * t;
            let back = (shift.y * a.cos() - shift.x * a.sin()).max(0.);
            let extra = 5.5 + back + (t * std::f32::consts::PI).sin() * (7. + wave);
            Vec3::new(
                (r.x + extra) * a.sin() + shift.x,
                y + rise * t,
                r.z - (r.y + extra) * a.cos() + shift.y,
            )
        };
        m.grid(sides, rows, true, |col, row| {
            let a = col as f32 * std::f32::consts::TAU / sides as f32;
            let t = row as f32 / (rows - 1) as f32;
            let p = strand(a, t);
            (
                p,
                tint(self.hair, 0.89 + 0.32 * t + 0.11 * (a * 14. + t * 4.).cos()),
                head,
            )
        });
        if self.tied {
            m.oval([0., 1702., 108.], [50., 51., 44.], self.hair, head);
            team.oval([0., 1702., 128.], [56., 54., 17.], [249, 249, 243], head);
            let (w, h) = if close { (36, 14) } else { (9, 6) };
            m.grid(w, h, true, |x, y| {
                let a = x as f32 * std::f32::consts::TAU / w as f32;
                let v = y as f32 / (h - 1) as f32 * 2.96 - 1.48;
                let fold = (a * 9. + v * 4.6).sin();
                let r = 61. + 2.6 * fold;
                let p = Vec3::new(
                    r * a.sin() * v.cos(),
                    1701. + v.sin() * 71.,
                    172. - a.cos() * v.cos() * r,
                );
                (p, tint(self.hair, 1.03 + 0.08 * fold), head)
            });
        }
        if !close {
            return;
        }
        let sheen = tint(self.hair, 1.23);
        for i in -13..=12 {
            let a = (i as f32 + 0.09 * (i as f32 * 23.).cos()) * std::f32::consts::TAU / 26.;
            let line: Vec<_> = (0..=11)
                .map(|j| {
                    let t = j as f32 / 12.;
                    let q = a + if self.tied {
                        0.38 * a.sin() * t
                    } else {
                        -0.78 * t
                    };
                    let p = strand(q, t);
                    let r = (std::f32::consts::PI * t).sin();
                    let width = if self.tied {
                        2.8
                    } else {
                        4.5 + 7. * a.cos().max(0.)
                    };
                    [p.x, p.y, p.z, 0.76 + width * r]
                })
                .collect();
            m.cord(&line, if i % 3 == 0 { sheen } else { self.hair }, head);
        }
        for s in [-1., 1.] {
            m.cord(
                &[
                    [s * 78., 1674., -34., 14.],
                    [s * 83., 1648., -31., 11.],
                    [s * 85., 1624., -20., 6.],
                    [s * 83., 1604., -19., 1.],
                ],
                self.hair,
                head,
            );
        }
        if self.tied {
            m.cord(
                &[
                    [-24., 1712., -85., 9.],
                    [-49., 1691., -79., 10.],
                    [-69., 1660., -68., 6.],
                    [-68., 1625., -61., 3.],
                    [-59., 1604., -60., 0.75],
                ],
                self.hair,
                head,
            );
        } else {
            m.cord(
                &[
                    [-5., 1703., -93., 10.],
                    [-27., 1689., -93., 8.],
                    [-39., 1672., -85., 4.],
                    [-43., 1664., -81., 0.6],
                ],
                self.hair,
                head,
            );
        }
    }
}
