//! 潮力発電所。整備橋は判定用の踏み板と同じ高さ。配管は通路より十分高く通す。
use super::*;
use std::f32::consts::{FRAC_PI_2, TAU};

const PETROL: Paint = [35, 86, 103];
const ICE: Paint = [162, 214, 228];
const AZURE: Paint = [43, 134, 183];

impl District {
    pub(super) fn step(&mut self, p: Plan) {
        // 縦板と左右の側面だけを張る。隣の段と重なる面を描かない。
        let c = p.origin.with_y(p.height);
        let depth = p.half.y * 2.;
        let direction = p.origin.x.signum();
        let steel = &mut self.frame.steel;
        steel.top(c, 0.5, depth, SLATE);
        steel.top(
            c + Vec3::new(0.19 * direction, 0.003, 0.),
            0.094,
            depth,
            GOLD,
        );
        let front = c + Vec3::X * (0.25 * direction);
        let z = Vec3::Z * direction * p.half.y;
        let rise = Vec3::Y * 0.1875;
        steel.face(
            [front + z - rise, front - z - rise, front - z, front + z],
            INK,
        );
        for sign in [-1., 1.] {
            let end = c + z * sign;
            let x = Vec3::X * (0.25 * direction * sign);
            steel.face(
                [(end - x).with_y(0.), (end + x).with_y(0.), end + x, end - x],
                PETROL,
            );
        }
    }

    pub(super) fn bridge(&mut self, p: Plan) {
        let steel = &mut self.frame.steel;
        steel.ends(p, 0., 0., SLATE);
        steel.band(p, (0., 0.), (0.12, 0.), INK);
        steel.band(p, (0.12, 0.), (p.height, 0.), GOLD);
        for x in -12..=12 {
            let z = p.half.y - 0.11;
            let c = p.origin.with_x(x as f32 * 1.22) - Vec3::Y * 0.05;
            steel.bar(c - Vec3::Z * z, c + Vec3::Z * z, Vec3::Y, [0.18, 0.12], INK);
            if x % 4 == 0 {
                self.frame.lights.face(
                    [
                        c + Vec3::new(-0.06, -0.065, -1.8),
                        c + Vec3::new(0.06, -0.065, -1.8),
                        c + Vec3::new(0.06, -0.065, 1.8),
                        c + Vec3::new(-0.06, -0.065, 1.8),
                    ],
                    LAMP,
                );
            }
        }
        for sign in [-1., 1.] {
            let z = sign * p.half.y;
            let c = p.origin + Vec3::Z * z;
            self.frame.marks.panel(
                Mark::Hazard,
                c + Vec3::Y * 0.31,
                Vec3::X * sign * 10.,
                Vec3::Y * 0.27,
            );
            steel.top(Vec3::new(0., 3.38, z * 0.97), 29.9, 0.19, GOLD);
            steel.top(Vec3::new(0., 3.38, z * 0.63), 29.9, 0.08, WHITE);
            // 両端の桁から斜めの支持材を渡す。
            for x in [-1., 1.] {
                let a = Vec3::new(x * 14.43, 2.32, z);
                let b = Vec3::new(x * 9.9, 2.79, z * 0.93);
                steel.bar(a, b, Vec3::Z, [0.41, 0.31], GOLD);
            }
        }
    }

    pub(super) fn cabinet(&mut self, p: Plan) {
        let f = &mut self.frame;
        let h = p.height;
        f.steel.ends(p, 0., 0.065, SLATE);
        f.steel.band(p, (0., 0.), (0.2, 0.), INK);
        f.steel.band(p, (0.2, 0.), (h - 0.17, 0.), AZURE);
        f.steel.band(p, (h - 0.17, 0.), (h - 0.07, 0.), GOLD);
        f.steel.band(p, (h - 0.07, 0.), (h, 0.065), PEARL);
        for side in p.sides() {
            if side.width < 1. {
                continue;
            }
            let count = (side.width / 2.4).ceil() as i32;
            for i in 0..count {
                let w = side.width / count as f32;
                let x = (i as f32 + 0.5 - count as f32 * 0.5) * w;
                f.steel
                    .face(side.panel(x, h * 0.5, w - 0.23, h - 0.51, 0.006), INK);
                f.marks.panel(
                    Mark::Vent,
                    side.point(x, h * 0.5, 0.008),
                    side.right * (w - 0.35),
                    Vec3::Y * (h - 0.6),
                );
                f.lights
                    .face(side.panel(x + w * 0.28, h - 0.3, 0.24, 0.038, 0.017), LAMP);
            }
        }
    }

    pub(super) fn turbine(&mut self, p: Plan) {
        let h = p.height;
        let f = &mut self.frame;
        let ring = p.half.min_element();
        self.masonry.band(p, (0., 0.), (0.55, 0.), INK);
        f.steel.band(p, (0.55, 0.), (0.91, 0.), GOLD);
        f.steel.band(p, (0.91, 0.), (h - 1., 0.12), PETROL);
        f.steel.band(p, (h - 1., 0.12), (h - 0.57, 0.), ICE);
        f.steel.band(p, (h - 0.57, 0.), (h, 0.), INK);
        f.steel.ends(p, 0., 0., SLATE);
        for side in p.sides() {
            let normal = side.outward();
            let radius = (side.width * 0.44).min((h - 2.25) * 0.475);
            let c = side.point(0., h * 0.5, 0.022);
            for (inner, outer, depth, color) in [
                (0., 1., 0., INK),
                (0.9, 1., 0.024, PEARL),
                (0.87, 0.91, 0.032, GOLD),
                (0.63, 0.65, 0.04, AZURE),
                (0., 0.225, 0.112, SEA),
                (0., 0.15, 0.119, SLATE),
            ] {
                f.steel.disc(
                    c + normal * depth,
                    normal,
                    radius * inner,
                    radius * outer,
                    color,
                );
            }
            // 風車型のフィンと外周の目盛り。羽の根元は固定ハブに隠す。
            for i in 0..12 {
                let delta = |i: f32, r: f32| {
                    let (s, co) = ((i + 0.5) * TAU / 12.).sin_cos();
                    c + normal * 0.062 + (side.right * co + Vec3::Y * s) * r * radius
                };
                let i = i as f32;
                f.steel.face(
                    [
                        delta(i, 0.17),
                        delta(i + 0.26, 0.845),
                        delta(i + 0.66, 0.81),
                        delta(i + 0.51, 0.17),
                    ],
                    if i as i32 % 2 == 0 { AZURE } else { SEA },
                );
                f.lights.face(
                    [
                        delta(i + 0.66, 0.81),
                        delta(i + 0.26, 0.845),
                        delta(i + 0.26, 0.862),
                        delta(i + 0.66, 0.827),
                    ],
                    LAMP,
                );
                f.steel.face(
                    [
                        delta(i, 0.91),
                        delta(i, 1.),
                        delta(i + 0.16, 1.),
                        delta(i + 0.16, 0.91),
                    ],
                    INK,
                );
            }
            for sign in [-1., 1.] {
                let x = (side.width * 0.5 - 0.24) * sign;
                f.steel.bar(
                    side.point(x, 0.25, 0.06),
                    side.point(x, h - 0.4, 0.06),
                    normal,
                    [0.35, 0.24],
                    SLATE,
                );
                f.lights
                    .face(side.panel(x, h * 0.51, 0.071, h * 0.58, 0.19), LAMP);
            }
        }
        let c = p.origin.with_y(h);
        f.steel
            .tube(c, c + Vec3::Y * 1.36, [ring * 0.94, ring * 0.79], 22, SEA);
        f.steel.tube(
            c + Vec3::Y * 1.36,
            c + Vec3::Y * 1.72,
            [ring * 0.79; 2],
            22,
            GOLD,
        );
        f.steel
            .disc(c + Vec3::Y * 1.72, Vec3::Y, 0., ring * 0.79, INK);
        for s in [-1., 1.] {
            let a = c + Vec3::X * ring * 0.32 * s;
            let b = a + Vec3::Y * 5.55;
            f.steel.tube(a, b, [0.93, 1.08], 12, SLATE);
            f.steel.tube(b - Vec3::Y * 0.8, b, [1.14; 2], 12, PEARL);
            f.steel.disc(b, Vec3::Y, 0., 1.14, INK);
            f.steel
                .tube(a + Vec3::Y * 2.15, a + Vec3::Y * 2.52, [1.07; 2], 12, GOLD);
        }
    }

    pub(super) fn factory(&mut self, p: Plan, small: bool) {
        let h = p.height;
        let color = if p.origin.z > 0. { AZURE } else { SEA };
        let sill = h * 0.54;
        self.sill(p, sill, color);
        let f = &mut self.frame;
        f.glazing.gradient(
            p,
            (sill, 0.055),
            (h - 1.25, 0.14),
            [87, 143, 164],
            [29, 54, 74],
        );
        f.steel.band(p, (h - 1.25, 0.14), (h - 0.36, 0.), color);
        f.steel.band(p, (h - 0.36, 0.), (h, 0.16), SLATE);
        f.steel.ends(p, 0., 0.16, INK);
        let sign = if p.origin.z > 0. {
            Mark::One
        } else {
            Mark::Two
        };
        for side in p.sides() {
            let count = (side.width / 2.2).ceil() as i32;
            let pitch = side.width / count as f32;
            for i in 0..=count {
                let x = i as f32 * pitch - side.width * 0.5;
                f.steel.bar(
                    side.point(x, 0., 0.),
                    side.point(x, h, 0.),
                    side.outward(),
                    [0.23, 0.24],
                    PETROL,
                );
                if i != count {
                    let x = x + pitch * 0.5;
                    f.marks.panel(
                        if i == count / 2 { sign } else { Mark::Vent },
                        side.point(x, sill * 0.52, 0.006),
                        side.right * (pitch - 0.28),
                        Vec3::Y * (sill - 0.82),
                    );
                    if !small {
                        f.lights
                            .face(side.panel(x, h - 0.19, pitch * 0.74, 0.075, 0.007), LAMP);
                    }
                }
            }
            f.marks.panel(
                Mark::Hazard,
                side.point(0., 0.19, 0.128),
                side.right * side.width,
                Vec3::Y * 0.28,
            );
        }
    }

    pub(super) fn pipes(&mut self) {
        let steel = &mut self.frame.steel;
        for side in [-1., 1.] {
            // 2 棟の天井を結ぶ太い連絡管。端部は円弧で下向きに曲げる。
            for (x, paint) in [(0., GOLD), (1.16, SEA)] {
                let y = 10.5 + x;
                let cx = x - 0.58;
                let bend = |t: f32| {
                    Vec3::new(
                        cx,
                        y - 2. + 2. * (FRAC_PI_2 * t).cos(),
                        side * (9. + 2. * (FRAC_PI_2 * t).sin()),
                    )
                };
                if side > 0. {
                    let a = bend(0.);
                    let b = a.with_z(-a.z);
                    steel.tube(b, a, [0.45; 2], 14, paint);
                    for j in -3..=3 {
                        let collar = a.with_z(j as f32 * 2.75);
                        steel.tube(
                            collar - Vec3::Z * 0.093,
                            collar + Vec3::Z * 0.093,
                            [0.51; 2],
                            14,
                            SLATE,
                        );
                    }
                }
                for i in 0..8 {
                    let a = bend(i as f32 / 8.);
                    let b = bend((i + 1) as f32 / 8.);
                    let tangent = (b - a).normalize();
                    steel.tube(
                        a - tangent * 0.058,
                        b + tangent * 0.058,
                        [0.45; 2],
                        14,
                        paint,
                    );
                }
                let a = bend(1.);
                steel.tube(a, a.with_y(8.), [0.45; 2], 14, paint);
            }
        }
    }
}
