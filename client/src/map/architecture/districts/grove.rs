//! 潮風を防ぐ温室。葉は花壇や大樹ごとにまとめ、同じ両面材を使う。
use super::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const RISE: f32 = 2.87;
const PINE: Paint = [22, 90, 78];
const BARK: Paint = [104, 70, 48];
const OLIVE: Paint = [143, 171, 54];
const LEAF: [Paint; 6] = [
    PINE,
    [30, 129, 83],
    [66, 148, 71],
    [129, 182, 69],
    OLIVE,
    [171, 193, 75],
];

struct Seed(u32);
impl Seed {
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.
    }
    fn radial(&mut self) -> Vec3 {
        let (s, c) = (self.unit() * TAU).sin_cos();
        Vec3::new(c, 0., s)
    }
}

fn blade(batch: &mut Batch, base: Vec3, dir: Vec3, width: f32, paint: Paint) {
    let w = dir.cross(Vec3::Y).normalize_or(Vec3::Z) * width;
    let up = Vec3::Y * dir.length() * 0.19;
    let tip = base + dir;
    let mid = base + dir * 0.58 + up;
    batch.leaf([base, mid - w, tip, mid + w], paint);
}

impl District {
    pub(super) fn flowerbed(&mut self, p: Plan) {
        let mut leaves = Batch::default();
        let steel = &mut self.frame.steel;
        let h = p.height;
        self.masonry.band(p, (0., 0.17), (0.14, 0.17), PINE);
        self.masonry.band(p, (0.14, 0.17), (h - 0.27, 0.), WHITE);
        steel.band(p, (h - 0.27, 0.), (h - 0.11, 0.), SEA);
        steel.band(p, (h - 0.11, 0.), (h, 0.07), WHITE);
        steel.ends(p, 0.17, 0.07, [62, 69, 48]);
        let mut seed = Seed(2759 ^ p.origin.x.to_bits() ^ p.origin.z.to_bits());
        let c = p.origin.with_y(h);
        // 縁に沿って植え、中央は背の低い葉で埋める。高さは視点の下に収める。
        for side in p.sides() {
            self.frame.lights.face(
                side.panel(0., h - 0.19, side.width * 0.77, 0.038, 0.008),
                [184, 255, 196],
            );
            let density = if self.low { 1.25 } else { 2. };
            let count = (side.width * density).ceil() as usize;
            for i in 0..count {
                let at = (i as f32 / count as f32 - 0.5) * side.width;
                let base = side.point(at, h, -0.275);
                for j in 0..if self.low { 4 } else { 7 } {
                    let dir = seed.radial() * (0.27 + 0.29 * seed.unit())
                        + Vec3::Y * (0.07 + seed.unit() * 0.33);
                    blade(
                        &mut leaves,
                        base,
                        dir,
                        if self.low { 0.16 } else { 0.105 },
                        LEAF[(i + j) % 5],
                    );
                }
                if i % 3 == 0 {
                    let head = base + Vec3::Y * (0.35 + 0.09 * seed.unit());
                    for k in 0..4 {
                        let flower = if i % 2 == 0 {
                            [254, 106, 59]
                        } else {
                            [255, 203, 48]
                        };
                        blade(
                            &mut leaves,
                            head,
                            seed.radial() * 0.127 + Vec3::Y * (0.013 * k as f32),
                            0.064,
                            flower,
                        );
                    }
                }
            }
        }
        for i in 0..(p.half.x * p.half.y * if self.low { 6. } else { 15. }) as usize {
            let base = c + Vec3::new(
                (seed.unit() * 2. - 1.) * (p.half.x - 0.48),
                0.,
                (seed.unit() * 2. - 1.) * (p.half.y - 0.48),
            );
            blade(
                &mut leaves,
                base,
                seed.radial() * 0.46 + Vec3::Y * 0.18,
                0.19,
                LEAF[i % 4],
            );
        }
        self.foliage.push(leaves);
    }

    pub(super) fn tree(&mut self, p: Plan) {
        let mut leaves = Batch::default();
        let mut seed = Seed(148653);
        let c = p.origin;
        let trunk = &mut self.masonry;
        // 各段で輪を共有し、折れ曲がる幹を下から見上げても空がのぞかないようにする。
        let ring = |p: Vec3, r: f32| -> [Vec3; 16] {
            std::array::from_fn(|i| {
                let (s, co) = (i as f32 * TAU / 16.).sin_cos();
                let ratio = if i % 2 == 0 { 1. } else { 0.92 };
                p + Vec3::new(co, 0., -s) * r * ratio
            })
        };
        let mut root = ring(c, 1.28);
        for j in 1..=5 {
            let at = c + Vec3::Y * (j as f32 * 1.7) + seed.radial() * 0.2;
            let next = ring(at, 1.23 - j as f32 * 0.14);
            for i in 0..16 {
                let k = (i + 1) % 16;
                trunk.face(
                    [root[i], root[k], next[k], next[i]],
                    if i % 3 == 0 { [125, 84, 56] } else { BARK },
                );
            }
            root = next;
        }
        trunk.face(root, BARK);
        for _ in 0..10 {
            let v = seed.radial();
            trunk.tube(
                c + v * 2.,
                c + Vec3::Y * (1.6 + seed.unit()),
                [0.1, 0.6],
                7,
                BARK,
            );
        }
        // 主枝、枝先、葉群を分けて、輪郭が球状にそろわないようにする。
        for j in 0..16 {
            let (s, co) = (j as f32 * 2.4).sin_cos();
            let radial = Vec3::new(s, 0., co);
            let base = c + Vec3::Y * (2.65 + j as f32 * 0.36);
            let spread = if j > 11 { 3.2 } else { 5.8 };
            let bent = base + radial * (0.32 * spread) + Vec3::Y * (1.5 + 0.85 * seed.unit());
            trunk.tube(base, bent, [0.47, 0.29], 8, BARK);
            for _ in 0..4 {
                let end = bent
                    + radial * (spread * (0.32 + 0.53 * seed.unit()))
                    + seed.radial() * 1.26
                    + Vec3::Y * (1.31 + seed.unit() * 1.95);
                trunk.tube(bent, end, [0.22, 0.054], 6, BARK);
                for _ in 0..6 {
                    let twig = end
                        + seed.radial() * (1.06 + seed.unit())
                        + Vec3::Y * (seed.unit() * 1.12 - 0.24);
                    trunk.tube(end, twig, [0.065, 0.023], 4, BARK);
                    for _ in 0..if self.low { 7 } else { 15 } {
                        let v = seed.radial();
                        let k = seed.unit();
                        let leaf = twig + v * seed.unit() + Vec3::Y * (k - 0.46) * 1.32;
                        let shade = (k * 3.8 + seed.unit() * 1.9) as usize;
                        blade(
                            &mut leaves,
                            leaf,
                            seed.radial() * 0.99 + Vec3::Y * (k - 0.25),
                            if self.low { 0.47 } else { 0.335 },
                            LEAF[shade],
                        );
                    }
                }
            }
        }
        self.foliage.push(leaves);
    }

    pub(super) fn dome(&mut self) {
        // 吹き抜けの内輪の下に発光帯を納める。天窓の外端は四つの温室の棟木に合わせる。
        let frame = &mut self.frame;
        let center = Vec3::Y * 17.2;
        let vertical = Vec3::Y * 0.39;
        for radius in [3.71, 4.76] {
            frame
                .steel
                .tube(center - vertical, center + vertical, [radius; 2], 56, WHITE);
            frame
                .steel
                .disc(center - vertical, Vec3::NEG_Y, radius - 0.26, radius, SEA);
            frame
                .steel
                .disc(center + vertical, Vec3::Y, radius - 0.26, radius, PEARL);
        }
        frame
            .lights
            .disc(center - vertical, Vec3::NEG_Y, 3.77, 4.41, [180, 255, 234]);
        for part in Arena::Grove.site().parts {
            if part.surface != Surface::Shop {
                continue;
            }
            let p = Plan::new(part.bounds, 0.);
            if p.origin.z.abs() > 20. {
                continue;
            }
            let ridge = p.origin + Vec3::Y * (p.height + RISE - 0.1);
            let arc = |edge: f32, t: f32| {
                let tip = ridge + Vec3::Z * (p.half.y - 0.78) * edge;
                let ray = tip.with_y(0.).normalize();
                let (sin, cos) = (t * FRAC_PI_2).sin_cos();
                let inner = ray * 3.6;
                inner.lerp(tip.with_y(0.), sin) + Vec3::Y * (tip.y + (center.y - tip.y) * cos)
            };
            // 葉脈状のトラス。アーチと桟の間に小さな半透明ガラスをはめる。
            for index in 0..16 {
                let a = index as f32 / 16.;
                let b = (index + 1) as f32 / 16.;
                let left = arc(-1., a);
                let right = arc(1., a);
                for edge in [-1., 0., 1.] {
                    let u = arc(edge, a);
                    let v = arc(edge, b);
                    let tangent = (right - left).normalize();
                    let (width, color) = if edge == 0. {
                        (0.14, SEA)
                    } else {
                        (0.36, WHITE)
                    };
                    frame.steel.bar(u, v, tangent, [width, width], color);
                    if edge != 0. {
                        frame
                            .steel
                            .bar(u + vertical, v + vertical, tangent, [0.11, 0.14], SEA);
                        frame
                            .steel
                            .bar(u, u + vertical, tangent, [0.088, 0.12], WHITE);
                    }
                    if edge < 1. {
                        frame.panes.face(
                            [u, v, arc(edge + 1., b), arc(edge + 1., a)],
                            [158, 246, 227],
                        );
                    }
                }
                if index % 2 == 0 {
                    for edge in [-1., 1.] {
                        frame
                            .steel
                            .bar(arc(0., a), arc(edge, a), Vec3::Y, [0.105, 0.12], PEARL);
                    }
                }
            }
            frame
                .steel
                .bar(arc(-1., 1.), arc(1., 1.), Vec3::Y, [0.51, 0.55], SEA);
        }
    }

    pub(super) fn nursery(&mut self, p: Plan, small: bool) {
        let h = p.height;
        let sill = if small { 1.1 } else { 2.24 };
        self.sill(p, sill, SEA);
        let f = &mut self.frame;
        f.glazing.gradient(
            p,
            (sill, 0.055),
            (h - 0.35, 0.09),
            if p.origin.z > 0. {
                [142, 210, 176]
            } else {
                [166, 199, 137]
            },
            [22, 69, 84],
        );
        f.steel.band(p, (h - 0.35, 0.09), (h, 0.), WHITE);
        f.steel.ends(p, 0., 0., PINE);
        for side in p.sides() {
            let n = side.outward();
            let w = side.width;
            let count = (w / 1.72).ceil() as i32;
            if !small {
                f.steel.face(
                    side.panel(0., h - 0.99, w, 0.32, -0.024),
                    if p.origin.z > 0. { SEA } else { OLIVE },
                );
            }
            for i in 0..=count {
                let x = w * (i as f32 / count as f32 - 0.5);
                f.steel.bar(
                    side.point(x, 0., 0.01),
                    side.point(x, h, 0.01),
                    n,
                    [0.124, 0.19],
                    WHITE,
                );
                if i == count {
                    continue;
                }
                let pad = w / count as f32;
                let x = x + pad * 0.5;
                f.steel
                    .face(side.panel(x, (sill + h) * 0.5, pad, 0.08, -0.025), PINE);
                if i % 2 == 0 && !small {
                    f.steel.bar(
                        side.point(x - pad * 0.42, sill + 0.12, 0.),
                        side.point(x + pad * 0.42, h - 0.41, 0.),
                        n,
                        [0.09, 0.11],
                        PEARL,
                    );
                }
            }
            let top = h - 0.16;
            f.lights
                .face(side.panel(0., top, w * 0.77, 0.068, 0.009), LAMP);
            // 帯の上に双葉の紋章。
            if side.outward().x.abs() > 0. && !small {
                f.marks.panel(
                    if p.origin.z > 0. {
                        Mark::One
                    } else {
                        Mark::Two
                    },
                    side.point(0., 1.13, 0.104),
                    side.right * 1.7,
                    Vec3::Y * 0.92,
                );
                continue;
            }
            let c = side.point(0., 2.21, 0.173);
            f.steel.disc(c, n, 0., 0.81, PINE);
            f.steel.disc(c + n * 0.012, n, 0.76, 0.82, LIME);
            for sign in [-1., 1.] {
                let stem = c - Vec3::Y * 0.38 + n * 0.021;
                let dx = side.right * sign;
                let dy = Vec3::Y;
                let mut leaf = [
                    stem,
                    stem + dx * 0.36 + dy * 0.23,
                    stem + dx * 0.49 + dy * 0.79,
                    stem + dx * 0.10 + dy * 0.58,
                ];
                if sign < 0. {
                    leaf.reverse();
                }
                f.lights.face(leaf, if sign > 0. { LIME } else { WHITE });
            }
        }
        // 栽培棟の曲面屋根。低画質では中間の桟を間引き、端の輪郭を残す。
        let x = p.half.x;
        let z = p.half.y;
        let rise = if small { 1.1 } else { RISE };
        let count = (z * if self.low { 0.42 } else { 0.96 }).ceil() as usize;
        let slices = if self.low { 8 } else { 12 };
        let at = |i: usize, t: f32| {
            let (sin, cos) = (PI * i as f32 / slices as f32).sin_cos();
            p.origin + Vec3::new(-cos * x, h + sin * rise, z * t)
        };
        for i in 0..slices {
            let a = at(i, -1.);
            let b = at(i + 1, -1.);
            let c = at(i + 1, 1.);
            let d = at(i, 1.);
            f.glazing.face(
                [a, d, c, b],
                if i == slices / 2 - 1 || i == slices / 2 {
                    [119, 188, 188]
                } else {
                    [77, 150, 153]
                },
            );
            for rib in 0..=count {
                let t = rib as f32 * 2. / count as f32 - 1.;
                f.steel
                    .bar(at(i, t), at(i + 1, t), Vec3::Z, [0.14, 0.14], WHITE);
            }
            for s in [-1., 1.] {
                let center = p.origin + Vec3::new(0., h - 0.09, z * s);
                let mut tri = [center, at(i + 1, s), at(i, s)];
                if s < 0. {
                    tri.reverse();
                }
                f.glazing.face(tri, SEA);
            }
        }
    }
}
