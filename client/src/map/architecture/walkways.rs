//! 階段、間仕切りと上層の床。通行判定と同じ外寸を使い、既存の材質にまとめる。
use super::*;

impl Works {
    /// 全地区とも階段の短辺が進行方向。原点に近い側に向かって上る。
    pub(super) fn step(&mut self, p: Plan, accent: Paint) {
        let along_x = p.half.x < p.half.y;
        let outward = if along_x {
            Vec3::X * p.origin.x.signum()
        } else {
            Vec3::Z * p.origin.z.signum()
        };
        let right = Vec3::Y.cross(outward);
        let span = right * p.half.max_element();
        let depth = outward * p.half.min_element();
        let c = p.origin + Vec3::Y * p.height;
        let front = c + depth;
        let rise = Vec3::Y * p.height.min(0.1875);
        let steel = &mut self.steel;
        steel.face(
            [
                c - span - depth,
                front - span,
                front + span,
                c + span - depth,
            ],
            SLATE,
        );
        steel.face(
            [
                front - span - rise,
                front + span - rise,
                front + span,
                front - span,
            ],
            SLATE,
        );
        // 上りでは目より高い段の上面が見えない。縁の色を蹴込みにも回す。
        let rim = front + outward * 0.002;
        steel.face(
            [
                rim - span - Vec3::Y * 0.054,
                rim + span - Vec3::Y * 0.054,
                rim + span,
                rim - span,
            ],
            accent,
        );
        let edge = front - outward * 0.013 + Vec3::Y * 0.003;
        let lip = edge - outward * 0.09;
        steel.face([lip - span, edge - span, edge + span, lip + span], accent);
        for sign in [-1., 1.] {
            let side = c + span * sign;
            let a = side + depth * sign;
            let b = side - depth * sign;
            steel.face([a.with_y(0.), b.with_y(0.), b, a], SLATE);
            let mark = rim - Vec3::Y * 0.103 + (span - right * 0.28) * sign;
            let dx = right * 0.17;
            let dy = Vec3::Y * 0.025;
            self.lights.face(
                [
                    mark - dx - dy,
                    mark + dx - dy,
                    mark + dx + dy,
                    mark - dx + dy,
                ],
                LAMP,
            );
        }
    }

    /// 胸壁も高い仕切りも不透明。視界が抜ける開口部は配置側で空けておく。
    pub(super) fn partition(&mut self, p: Plan, accent: Paint) {
        let h = p.height;
        let steel = &mut self.steel;
        steel.ends(p, 0., 0., PEARL);
        steel.band(p, (0., 0.), (0.18, 0.), INK);
        steel.band(p, (0.18, 0.), (0.24, 0.035), accent);
        steel.gradient(p, (0.24, 0.035), (h - 0.14, 0.035), SLATE, accent);
        steel.band(p, (h - 0.14, 0.035), (h - 0.08, 0.), INK);
        steel.band(p, (h - 0.08, 0.), (h, 0.), PEARL);
        for side in p.sides().into_iter().filter(|s| s.width > 0.9) {
            let count = (side.width / 1.4).ceil() as usize;
            for i in 0..=count {
                let x = (side.width - 0.12) * (i as f32 / count as f32 - 0.5);
                steel.face(side.panel(x, h * 0.5 + 0.05, 0.09, h - 0.38, -0.023), PEARL);
            }
            self.lights.face(
                side.panel(0., h - 0.24, side.width * 0.7, 0.038, -0.008),
                LAMP,
            );
        }
    }

    /// 桟敷、観察回廊、整備橋の踊り場。桁と照明は床の長さに合わせて反復する。
    pub(super) fn gallery(&mut self, p: Plan, accent: Paint, deck: Paint) {
        let steel = &mut self.steel;
        steel.ends(p, 0., 0., deck);
        steel.band(p, (0., 0.), (0.11, 0.), INK);
        steel.band(p, (0.11, 0.), (p.height - 0.09, 0.), accent);
        steel.band(p, (p.height - 0.09, 0.), (p.height, 0.), PEARL);
        let (along, cross, length, width) = if p.half.x >= p.half.y {
            (Vec3::X, Vec3::Z, p.half.x, p.half.y)
        } else {
            (Vec3::Z, Vec3::NEG_X, p.half.y, p.half.x)
        };
        let top = p.origin + Vec3::Y * (p.height + 0.003);
        let strip = |c: Vec3, a: f32, b: f32| {
            let x = along * a;
            let z = cross * b;
            [c - x - z, c - x + z, c + x + z, c + x - z]
        };
        let count = (length * 1.45).ceil() as i32;
        for i in 1..count {
            let offset = along * (length * (2. * i as f32 / count as f32 - 1.));
            steel.face(strip(top + offset, 0.016, width - 0.39), INK);
            let joist = p.origin + offset - Vec3::Y * 0.05;
            let reach = cross * (width - 0.07);
            steel.bar(joist - reach, joist + reach, Vec3::Y, [0.13, 0.11], SLATE);
            if i % 3 == 1 {
                let mut lamp = strip(joist - Vec3::Y * 0.058, 0.047, width * 0.53);
                lamp.reverse();
                self.lights.face(lamp, LAMP);
            }
        }
        for sign in [-1., 1.] {
            steel.face(
                strip(top + cross * (sign * (width - 0.23)), length - 0.06, 0.067),
                accent,
            );
        }
    }
}
