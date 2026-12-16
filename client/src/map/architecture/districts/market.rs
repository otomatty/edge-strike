//! 朝市。海から吹く風を通す布の庇、競り時計、魚箱、広場を渡る提灯。
use super::*;
use std::f32::consts::{PI, TAU};

const TEA: Paint = [28, 103, 105];
const CEDAR: Paint = [147, 81, 45];
const AMBER: Paint = [255, 187, 91];

impl District {
    pub(super) fn clock(&mut self, p: Plan) {
        self.sill(p, 1.14, RED);
        let frame = &mut self.frame;
        frame.steel.band(p, (1.14, 0.055), (4.1, 0.05), TEA);
        frame.steel.band(p, (4.1, 0.05), (4.42, -0.23), RED);
        frame.steel.band(p, (4.42, -0.23), (4.57, -0.23), WHITE);
        frame.steel.band(p, (4.57, -0.23), (4.66, -0.02), SLATE);
        frame.steel.band(p, (4.66, -0.02), (7.46, -0.02), INK);
        frame.steel.band(p, (7.46, -0.02), (7.6, -0.32), RED);
        for side in p.sides() {
            let normal = side.outward();
            let c = side.point(0., 6.08, 0.055);
            frame.steel.disc(c, normal, 1.14, 1.29, AMBER);
            frame.lights.disc(c, normal, 0., 1.13, [255, 232, 181]);
            for i in 0..12 {
                let (s, co) = (i as f32 * TAU / 12.).sin_cos();
                let radial = side.right * s + Vec3::Y * co;
                frame.steel.bar(
                    c + radial * 0.87,
                    c + radial * 1.065,
                    normal,
                    [0.065, 0.045],
                    INK,
                );
            }
            for (dx, dy) in [(-0.55, 0.28), (0.78, 0.45)] {
                frame.steel.bar(
                    c + normal * 0.038,
                    c + normal * 0.038 + side.right * dx + Vec3::Y * dy,
                    normal,
                    [0.09, 0.06],
                    INK,
                );
            }
            frame.steel.disc(c + normal * 0.08, normal, 0., 0.12, RED);
            frame
                .steel
                .face(side.panel(0., 2.7, 2.8, 1.95, -0.035), INK);
            fish(&mut frame.steel, side, 2.72, 0.86, WHITE);
            for x in [-1.48, 1.48] {
                frame.steel.bar(
                    side.point(x, 0.19, 0.),
                    side.point(x, 4.06, 0.),
                    normal,
                    [0.11, 0.14],
                    RED,
                );
            }
            let a = side.point(-2.45, 7.62, 0.55);
            let b = side.point(2.45, 7.62, 0.55);
            let cap = Vec3::Y * 9.7;
            frame.steel.face([a, b, cap], TEA);
            frame.steel.bar(a, b, normal, [0.22, 0.2], RED);
            frame.steel.bar(a, cap, normal, [0.08, 0.12], GOLD);
        }
        frame
            .steel
            .tube(Vec3::Y * 9.5, Vec3::Y * 10.75, [0.12, 0.04], 8, GOLD);
        frame
            .lights
            .tube(Vec3::Y * 10.48, Vec3::Y * 10.78, [0.11, 0.1], 8, AMBER);
    }

    pub(super) fn market(&mut self, p: Plan, small: bool) {
        let h = p.height;
        let red = (p.origin.x + p.origin.z * 0.24).is_sign_positive();
        let accent = match (red, p.origin.z.abs() > 20., small) {
            (true, true, true) => [232, 142, 37],
            (false, _, true) if p.origin.z < -2. => [51, 99, 159],
            (true, _, _) => RED,
            _ => TEA,
        };
        self.sill(p, 1.12, accent);
        let f = &mut self.frame;
        f.steel.ends(p, 0., 0., TEA);
        f.steel.band(p, (1.12, 0.055), (1.26, 0.), CEDAR);
        f.glazing
            .gradient(p, (1.26, 0.), (h - 0.62, 0.), [62, 113, 116], [11, 26, 36]);
        f.steel.band(p, (h - 0.62, 0.), (h - 0.11, 0.), accent);
        f.steel.band(p, (h - 0.11, 0.), (h, -0.12), INK);
        for side in p.sides() {
            let w = side.width;
            let n = side.outward();
            let post_count = (w / 1.75).ceil() as u32;
            for i in 0..=post_count {
                let x = w * (i as f32 / post_count as f32 - 0.5);
                f.steel.bar(
                    side.point(x, 0.16, 0.),
                    side.point(x, h, 0.),
                    n,
                    [0.145, 0.15],
                    CEDAR,
                );
            }
            if !small {
                f.steel.face(side.panel(0., 3.67, w, 0.45, 0.015), WHITE);
                for i in 0..post_count {
                    let x = w * ((i as f32 + 0.5) / post_count as f32 - 0.5);
                    if i % 3 == 0 {
                        f.steel.face(
                            side.panel(x, 2.09, w / post_count as f32 - 0.14, 1.62, 0.022),
                            TEA,
                        );
                        f.marks.panel(
                            Mark::Vent,
                            side.point(x, 2.12, 0.028),
                            side.right * 1.15,
                            Vec3::Y * 1.3,
                        );
                    }
                }
            }
            let eave = if small { h - 0.26 } else { 3.79 };
            f.steel
                .face(side.panel(0., eave - 0.16, w, 0.26, 0.055), INK);
            let strips = ((w / 1.04).ceil() * 2. + 1.) as i32;
            let dx = w / strips as f32;
            for i in 0..strips {
                let x = -0.5 * w + dx * i as f32;
                let tone = if i % 2 == 0 { accent } else { WHITE };
                let pt = |t, y, z| side.point(x + dx * t, eave + y, z);
                // 庇の垂れを折り線で作り、縁は一枚ごとに弧を付ける。
                let a = pt(0., -0.48, 0.99);
                let b = pt(1., -0.48, 0.99);
                self.fabric
                    .face([a, b, pt(1., 0., 0.02), pt(0., 0., 0.02)], tone);
                self.fabric.face(
                    [
                        a,
                        pt(0., -0.67, 0.992),
                        pt(0.25, -0.75, 0.998),
                        pt(0.75, -0.75, 0.998),
                        pt(1., -0.67, 0.992),
                        b,
                    ],
                    tone,
                );
            }
            let sign_w = if small { 2.28 } else { 3.28 };
            let y = if small { 1.86 } else { h - 1.08 };
            f.steel
                .face(side.panel(0., y, sign_w + 0.1, 1.12, 0.083), AMBER);
            f.steel.face(side.panel(0., y, sign_w, 1.04, 0.09), accent);
            if n.z == 0. {
                f.marks.panel(
                    if p.origin.z > 0. {
                        Mark::One
                    } else {
                        Mark::Two
                    },
                    side.point(0., y, 0.095),
                    side.right * 1.72,
                    Vec3::Y * 0.87,
                );
            } else {
                fish(&mut f.steel, side, y, 0.6, WHITE);
            }
            f.lights
                .face(side.panel(0., 1.21, w * 0.8, 0.045, 0.084), AMBER);
        }
        // 連棟の屋根は大きな棟だけに付ける。
        if !small {
            let roof = p.origin.with_y(h);
            let x = Vec3::X * (p.half.x + 0.27);
            let z = Vec3::Z * (p.half.y + 0.27);
            let ridge = roof + Vec3::Y * 1.52;
            for sign in [-1., 1.] {
                let r = roof + x * sign;
                f.steel.face(
                    [
                        r + z * sign,
                        r - z * sign,
                        ridge - z * sign,
                        ridge + z * sign,
                    ],
                    TEA,
                );
                f.steel.face(
                    [
                        roof - x * sign + z * sign,
                        roof + x * sign + z * sign,
                        ridge + z * sign,
                    ],
                    accent,
                );
                for j in 0..=6 {
                    let at = z * (j as f32 / 3. - 1.);
                    f.steel
                        .bar(r + at, ridge + at, Vec3::Z, [0.05, 0.067], SLATE);
                }
            }
            f.steel
                .bar(ridge - z, ridge + z, Vec3::Y, [0.16, 0.15], RED);
        }
    }

    pub(super) fn counter(&mut self, p: Plan) {
        self.sill(p, p.height, TEA);
        self.frame.steel.ends(p, 0., 0.06, CEDAR);
        let along_x = p.half.x > p.half.y;
        let (across, forward) = if along_x {
            (Vec3::X, Vec3::Z)
        } else {
            (Vec3::Z, -Vec3::X)
        };
        let count = (p.half.max_element() * 2.1).floor() as i32;
        let span = (p.half.max_element() * 2. - 0.33) / count as f32;
        let depth = p.half.min_element() * 1.6;
        for i in 0..count {
            let c =
                p.origin.with_y(p.height) + across * ((i as f32 + 0.5 - count as f32 * 0.5) * span);
            let color = if i % 2 == 0 { RED } else { SEA };
            for sign in [-1., 1.] {
                let v = forward * (sign * depth * 0.5);
                let u = across * (span * 0.485);
                self.frame
                    .steel
                    .bar(c + v - u, c + v + u, Vec3::Y, [0.14, 0.05], color);
                self.frame.steel.bar(
                    c + u * sign - v,
                    c + u * sign + v,
                    Vec3::Y,
                    [0.14, 0.05],
                    color,
                );
            }
            for j in 0..4 {
                let middle = c + forward * ((j as f32 - 1.5) * depth / 4.) + Vec3::Y * 0.055;
                let tip = middle + across * span * 0.36;
                let tail = middle - across * span * 0.34;
                let fin = forward * 0.115;
                self.frame
                    .steel
                    .face([tail, middle + fin, tip, middle - fin], [153, 202, 207]);
                self.frame.steel.face(
                    [tail, tail - across * 0.06 - fin, tail - across * 0.06 + fin],
                    AMBER,
                );
            }
        }
    }

    pub(super) fn festoons(&mut self) {
        for sign in [-1., 1.] {
            for (z, x1, x2, y) in [
                (15.5, -10., 15., 7.83),
                (23.3, -23., 24., 9.17),
                (33.6, -15., 14., 6.96),
                (1.43, 1.78, 23., 7.68),
                (-1.43, 1.78, 23., 7.68),
            ] {
                let at = |t: f32| {
                    Vec3::new(
                        sign * (x1 + (x2 - x1) * t),
                        y - (PI * t).sin() * 1.5,
                        sign * z,
                    )
                };
                for t in [0., 1.] {
                    if z.abs() < 2. && t == 0. {
                        continue;
                    }
                    let stanchion = at(t);
                    self.frame.steel.tube(
                        stanchion.with_y(if z.abs() < 2. { 4.8 } else { 3.3 }),
                        stanchion + Vec3::Y * 0.27,
                        [0.089, 0.056],
                        8,
                        CEDAR,
                    );
                    self.frame.steel.tube(
                        stanchion + Vec3::Y * 0.21,
                        stanchion + Vec3::Y * 0.38,
                        [0.12, 0.08],
                        8,
                        GOLD,
                    );
                }
                let count = if z.abs() < 2. { 8 } else { 16 };
                for i in 1..=count {
                    let c = at(i as f32 / count as f32);
                    self.frame.steel.bar(
                        at((i - 1) as f32 / count as f32),
                        c,
                        Vec3::Z,
                        [0.038, 0.035],
                        INK,
                    );
                    if i % 2 == 0 {
                        continue;
                    }
                    let middle = c - Vec3::Y * 0.39;
                    let ink = if i % 4 == 1 { RED } else { AMBER };
                    let up = Vec3::Y * 0.25;
                    self.fabric.tube(middle + up, middle, [0.14, 0.26], 10, ink);
                    self.fabric.tube(middle, middle - up, [0.26, 0.14], 10, ink);
                    self.frame.steel.tube(
                        middle - up * 1.29,
                        middle + up * 1.62,
                        [0.117, 0.112],
                        7,
                        INK,
                    );
                    self.frame.lights.tube(
                        middle - up * 0.13,
                        middle + up * 0.13,
                        [0.268; 2],
                        10,
                        [255, 216, 145],
                    );
                }
            }
        }
    }
}

fn fish(batch: &mut Batch, side: Side, y: f32, scale: f32, paint: Paint) {
    let pt = |u: f32, v: f32| side.point(u * scale, y + v * scale, 0.096);
    batch.face(
        [
            pt(-1.04, 0.),
            pt(-0.42, -0.5),
            pt(0.32, -0.38),
            pt(1.05, 0.),
            pt(0.32, 0.38),
            pt(-0.42, 0.5),
        ],
        paint,
    );
    batch.face([pt(0.79, 0.), pt(1.41, -0.52), pt(1.41, 0.52)], paint);
    batch.face([pt(-0.34, 0.47), pt(0.22, 0.31), pt(0.03, 0.76)], GOLD);
    batch.face(
        side.panel(
            -0.55 * scale,
            y + scale * 0.07,
            0.19 * scale,
            0.19 * scale,
            0.105,
        ),
        INK,
    );
}
