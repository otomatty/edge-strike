//! 装備の下に見える眉や目元、髭、頬に引いたペイントで二人を描き分ける。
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
        m.loft(0., if close { 60 } else { 16 }, &rings, |mut p, a| {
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
                    (skin[i] as f32).lerp(self.hair[i] as f32, beard * 0.87) as u8
                });
            }
            (p, tint(skin, shade), head)
        });
        if !close {
            // 遠くで顔の向きを読むため、目鼻の暗部だけを輪郭に沿わせる。
            for s in [-1., 1.] {
                m.grid(5, 2, false, |i, j| {
                    let t = i as f32 - 2.;
                    let x = s * 34. + t * 10.;
                    let y = 1629. + 2. * s * t + (11. - 1.7 * t * t) * j as f32;
                    (Vec3::new(x, y, self.front(x, y) - 3.), [58, 44, 35], head)
                });
            }
            m.grid(5, 2, false, |i, j| {
                let x = 11. * (i as f32 - 2.);
                let y = 1548. + 6. * j as f32;
                (Vec3::new(x, y, self.front(x, y) - 3.), self.lips, head)
            });
            return;
        }
        for s in [-1., 1.] {
            self.paint(m, s);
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
            let x = s * center + u * if self.tied { 17.9 } else { 17.6 };
            let y = 1630. + u * s * 1.45 + v * h * if v > 0. { 6.5 } else { 4.6 };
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
                    .max(-4.6)
                    .lerp((0.45 + scale).min(6.3), j as f32 / 4.);
                let p = position(
                    (u * radius - s * 0.8) / 17.6,
                    v / if v > 0. { 6.3 } else { 4.6 },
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
                y - 2. + 0.09 * (x - 24.)
            } else {
                y - 4. + 0.14 * (x - 26.)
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
            let line = if self.tied {
                -1.8 * u * u - 0.9 * u
            } else {
                -2.5 * u * u
            };
            let y = 1550.
                + line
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

pub(super) fn sculpt(body: &mut Model, player: usize, close: bool) {
    let face = if player == 0 {
        Face {
            tied: false,
            skin: [220, 158, 121],
            hair: [61, 39, 32],
            lips: [151, 95, 77],
        }
    } else {
        Face {
            tied: true,
            skin: [182, 117, 81],
            hair: [38, 29, 39],
            lips: [134, 77, 65],
        }
    };
    face.head(body, close);
    face.trim(body, close);
}

impl Face {
    fn paint(&self, m: &mut Model, s: f32) {
        // 頬の凹凸に沿って先細りの線を引く。まばたきに巻き込まない。
        let ink = if self.tied {
            [73, 61, 45]
        } else {
            [63, 64, 62]
        };
        for n in 0..2 {
            m.grid(12, 3, false, |i, j| {
                let t = i as f32 / 11.;
                let a = if s > 0. { t } else { 1. - t };
                let fade = (std::f32::consts::PI * a).sin().max(0.);
                let u = if n == 0 { a } else { a * (0.72 + s * 0.13) };
                let x = s * (20. + u * 45. + n as f32 * 7.);
                let edge = (4.7 - (n as f32) * 2.4) * (0.12 + 0.88 * fade);
                let slope = if self.tied { -21. } else { -7. };
                let y = 1610. - 10.7 * n as f32
                    + slope * u
                    + (j as f32 - 1.) * edge
                    + (u * 17. + s * 5.).sin() * 0.65;
                let color = tint(ink, 1. + (1. - fade) * 0.74 + (i as f32 * 19.).cos() * 0.13);
                (Vec3::new(x, y, self.front(x, y) - 1.3), color, bind(HEAD))
            });
        }
    }
    fn trim(&self, m: &mut Model, close: bool) {
        let head = bind(HEAD);
        let (sides, rows) = if close { (36, 10) } else { (14, 5) };
        // 低く束ねた髪、または短く刈った襟足。帽子の中は描かない。
        m.grid(sides, rows, true, |i, j| {
            let a = i as f32 * std::f32::consts::TAU / sides as f32;
            let t = j as f32 / (rows - 1) as f32;
            let base = 1628. + a.cos() * 56. + (a * 7.).cos() * 1.3;
            let y = base + (1709. - base) * t;
            let r = self.section(y);
            let thickness = if self.tied { 6. } else { 5. };
            let p = Vec3::new(
                (r.x + thickness) * a.sin(),
                y,
                r.z - (r.y + thickness) * a.cos(),
            );
            (p, tint(self.hair, 1.09 + 0.12 * (a * 13.).cos()), head)
        });
        if self.tied {
            let (n, h) = if close { (24, 10) } else { (9, 5) };
            m.grid(n, h, true, |i, j| {
                let a = i as f32 * std::f32::consts::TAU / n as f32;
                let b = j as f32 / (h - 1) as f32 * 2.91 - 1.455;
                let k = (a * 8. + b * 3.2).sin();
                let rad = (50. + 3.1 * k) * b.cos();
                let p = Vec3::new(rad * a.sin(), 1629. + b.sin() * 52., 123. - rad * a.cos());
                (p, tint(self.hair, 1.08 + k * 0.23), head)
            });
        }
    }
}
