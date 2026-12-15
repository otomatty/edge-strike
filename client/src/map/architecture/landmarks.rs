//! 中央の管制棟と荷役クレーンの外装。プレイヤーが接する部分は既存の平面に沿わせる。
use super::{Aabb, BLUE, INK, LAMP, Mark, ORANGE, PEARL, Plan, SLATE, Vec3, Works};

impl Works {
    /// 搬入場から中央へ向かう塗装。反対側から見ても三角形の表が上を向く。
    pub(super) fn arrows(&mut self, center: Vec3, sign: f32) {
        let accent = if sign > 0. { BLUE } else { ORANGE };
        let point = |x, z: f32| center + Vec3::new(x * sign, 0.004, -z * sign);
        for (start, color) in [(0., accent), (0.52, PEARL)] {
            for (a, b, dz) in [(-0.93, 0., 0.34), (0., 0.93, -0.34)] {
                let z = start + if a == 0. { 0.34 } else { 0. };
                self.steel.face(
                    [
                        point(a, z),
                        point(b, z + dz),
                        point(b, z + dz + 0.14),
                        point(a, z + 0.14),
                    ],
                    color,
                );
            }
        }
    }

    pub(super) fn entrance(&mut self, bounds: Aabb) {
        let p = Plan::new(bounds, 0.10);
        for side in p.sides() {
            let forward = side.right.cross(Vec3::Y);
            let end = side.width * 0.5;
            let accent = if forward.x + forward.z > 0. {
                BLUE
            } else {
                ORANGE
            };
            for sign in [-1., 1.] {
                let x = (end - 0.33) * sign;
                self.steel.face(side.panel(x, 1.6, 0.57, 3.2, 0.012), INK);
                self.steel
                    .face(side.panel(x, 0.59, 0.47, 1.04, 0.017), accent);
                self.marks.panel(
                    Mark::Hazard,
                    side.point(x, 0.42, 0.017),
                    side.right * 0.47,
                    Vec3::Y * 0.13,
                );
                self.steel
                    .face(side.panel(x, 1.91, 0.13, 1.38, 0.017), SLATE);
                self.lights
                    .face(side.panel(x, 1.97, 0.052, 1.1, 0.022), LAMP);
                let a = side.point(x, 2.66, 0.012);
                let b = side.point(x - sign * 0.47, 3.21, 0.012);
                self.steel.bar(a, b, forward, [0.27, 0.056], PEARL);
            }
            self.steel
                .face(side.panel(0., 3.2, side.width - 1.35, 0.24, 0.008), PEARL);
            self.steel
                .face(side.panel(0., 3.2, side.width - 1.73, 0.09, 0.012), accent);
        }
    }

    /// 屋上には計器室と標識灯を重ね、両側のクレーンと輪郭を変える。
    pub(super) fn beacon(&mut self, bounds: Aabb) {
        let c = ((bounds.min + bounds.max) * 0.5).with_y(bounds.max.y);
        let hut = Plan::new(
            Aabb::from_min_max(
                c + Vec3::new(-1.59, 0., -1.06),
                c + Vec3::new(1.59, 0.84, 1.06),
            ),
            0.26,
        );
        self.steel.ends(hut, 0., 0.31, SLATE);
        self.steel.band(hut, (0., 0.), (0.33, 0.), INK);
        self.steel.band(hut, (0.33, 0.), (0.46, 0.), ORANGE);
        self.steel.band(hut, (0.46, 0.), (0.84, 0.31), PEARL);
        for side in hut.sides() {
            self.marks.panel(
                Mark::Vent,
                side.point(0., 0.19, 0.),
                side.right * (side.width - 0.21),
                Vec3::Y * 0.26,
            );
        }
        for s in [-1., 1.] {
            let foot = c + Vec3::new(s * 1.75, -0.02, s * 0.49);
            let top = c + Vec3::new(s * 0.82, 1.37, s * 0.49);
            self.steel.bar(foot, top, Vec3::Z, [0.27, 0.4], SLATE);
            self.steel
                .bar(top, top + Vec3::Y * 0.24, Vec3::Z, [0.33, 0.44], ORANGE);
            self.steel
                .bar(top, top + Vec3::Y * 1.22, Vec3::Z, [0.074, 0.074], INK);
            self.lights.bar(
                top + Vec3::Y * 1.22,
                top + Vec3::Y * 1.42,
                Vec3::Z,
                [0.12, 0.12],
                [255, 89, 49],
            );
        }
        self.steel
            .bar(c, c + Vec3::Y * 1.62, Vec3::Z, [0.44, 0.46], INK);
        self.steel.bar(
            c + Vec3::Y * 1.62,
            c + Vec3::Y * 3.42,
            Vec3::Z,
            [0.09, 0.09],
            PEARL,
        );
        self.lights.bar(
            c + Vec3::Y * 3.42,
            c + Vec3::Y * 3.65,
            Vec3::Z,
            [0.16, 0.16],
            LAMP,
        );
        for h in [1.56, 2.04] {
            let across = Vec3::X * (3.85 - h * 1.32);
            self.steel.bar(
                c - across + Vec3::Y * h,
                c + across + Vec3::Y * h,
                Vec3::Z,
                [0.115, 0.12],
                SLATE,
            );
        }
    }

    /// 桁の高いところだけに筋交いを通して、デッキ上での移動や視界を妨げない。
    pub(super) fn gantry(&mut self, bounds: Aabb) {
        let c = ((bounds.min + bounds.max) * 0.5).with_y(bounds.min.y);
        let sign = c.x.signum();
        for facing in [-1., 1.] {
            let at = |x, y| c + Vec3::new(x * sign, y, facing * 0.41);
            for (x, end) in [(-2.16, -4.28), (2.44, 4.58)] {
                self.steel
                    .bar(at(x, -1.79), at(end, 0.), Vec3::Z, [0.27, 0.20], SLATE);
                self.steel
                    .bar(at(x, -1.49), at(end, 0.27), Vec3::Z, [0.108, 0.19], ORANGE);
            }
            self.steel.bar(
                at(-2.04, -1.51),
                at(2.44, -0.16),
                Vec3::Z,
                [0.15, 0.16],
                INK,
            );
            self.steel.bar(
                at(2.44, -1.51),
                at(-2.04, -0.16),
                Vec3::Z,
                [0.15, 0.16],
                SLATE,
            );
            self.steel.bar(
                at(-5.13, -0.03),
                at(5.13, -0.03),
                Vec3::Z,
                [0.12, 0.47],
                INK,
            );
            let lamp = at(0., -0.13);
            self.lights.bar(
                lamp - Vec3::X * 1.24,
                lamp + Vec3::X * 1.24,
                Vec3::Z,
                [0.078, 0.14],
                LAMP,
            );
        }
    }
}
