//! 回廊の防護窓と、対岸の係留船。窓越しにも港の奥行きが分かるようにする。
use super::{Aabb, BLUE, Batch, INK, LAMP, ORANGE, PEARL, Plan, SLATE, Vec3, Works};
use crate::map::quay::{LINTEL, SILL, spans};

impl Works {
    pub(super) fn windows(&mut self, wall: Aabb) {
        let along = wall.max.x.signum();
        let inward = Vec3::X * -along;
        let x = (wall.max.x + wall.min.x) * 0.5;
        for (lo, hi) in spans(wall) {
            let a = Vec3::new(x, SILL, lo);
            let b = Vec3::new(x, SILL, hi);
            let up = Vec3::Y * (LINTEL - SILL);
            let mut pane = [a, b, b + up, a + up];
            if along < 0. {
                pane.reverse();
            }
            self.panes.face(pane, [152, 222, 234]);
            for y in [SILL + 0.055, LINTEL - 0.055] {
                self.steel
                    .bar(a.with_y(y), b.with_y(y), inward, [0.115, 0.42], INK);
            }
            for (bottom, sign) in [(a, 1.), (b, -1.)] {
                let top = bottom + up + Vec3::Z * (0.92 * sign);
                self.steel.bar(bottom, top, inward, [0.23, 0.36], SLATE);
                let near = inward * 0.187;
                self.steel
                    .bar(bottom + near, top + near, inward, [0.093, 0.022], PEARL);
            }
            let mid = (a + b) * 0.5;
            self.steel.bar(mid, mid + up, inward, [0.09, 0.14], SLATE);
            let inner = inward * 0.17;
            self.steel.bar(
                a.with_y(1.26) + inner,
                b.with_y(1.26) + inner,
                inward,
                [0.065, 0.072],
                INK,
            );
            let lamp = mid.with_y(LINTEL - 0.055) + inward * 0.214;
            self.lights.face(
                [
                    lamp - Vec3::Z * along - Vec3::Y * 0.021,
                    lamp + Vec3::Z * along - Vec3::Y * 0.021,
                    lamp + Vec3::Z * along + Vec3::Y * 0.021,
                    lamp - Vec3::Z * along + Vec3::Y * 0.021,
                ],
                LAMP,
            );
        }
    }

    pub(super) fn roof(&mut self, plan: Plan) {
        let center = plan.origin.with_y(plan.origin.y + plan.height);
        let x = plan.half.x - 0.73;
        let z = plan.half.y - 0.81;
        let panel = |u, v, half_x, half_z, level| {
            let c = center + Vec3::new(u, level, v);
            let a = Vec3::X * half_x;
            let b = Vec3::Z * half_z;
            [c - a - b, c - a + b, c + a + b, c + a - b]
        };
        let rows = (z / 1.48).ceil() as i32;
        let pitch = (2. * z) / rows as f32;
        for sign in [-1., 1.] {
            self.steel
                .face(panel(sign * x * 0.88, 0., 0.072, z, 0.008), PEARL);
            for i in 0..rows {
                let v = ((i as f32 + 0.5) - rows as f32 * 0.5) * pitch;
                self.steel.face(
                    panel(sign * x * 0.46, v, x * 0.29, pitch * 0.46, 0.01),
                    SLATE,
                );
                self.glazing.face(
                    panel(sign * x * 0.46, v, x * 0.255, pitch * 0.40, 0.017),
                    [56, 102, 118],
                );
            }
        }
    }
}

/// 船体と貨物はマップを切り替えても共通。細い桟と帯も一つの描画にまとめる。
pub(super) fn boats() -> Batch {
    let mut batch = Batch::default();
    for sign in [-1., 1.] {
        let c = Vec3::new(sign * 43., 0., 1.);
        let hull = Plan::new(
            Aabb::from_min_max(
                c + Vec3::new(-4.6, -1., -15.8),
                c + Vec3::new(4.6, 1.43, 15.8),
            ),
            2.8,
        );
        batch.ends(hull, 0.71, 0., SLATE);
        batch.band(hull, (0., 0.71), (1., 0.28), [172, 67, 39]);
        batch.band(hull, (1., 0.28), (2.23, 0.), INK);
        batch.band(hull, (2.23, 0.), (2.43, 0.), PEARL);
        // 船橋のガラス帯と上部の標識。
        let bridge = c + Vec3::Z * (10. * sign);
        let housing = Plan::new(
            Aabb::from_min_max(
                bridge + Vec3::new(-3.4, 1.43, -2.38),
                bridge + Vec3::new(3.4, 7.01, 2.38),
            ),
            0.66,
        );
        batch.ends(housing, 0.7, 0., INK);
        batch.band(housing, (0., 0.7), (3.26, 0.7), PEARL);
        batch.band(housing, (3.26, 0.7), (3.95, 0.24), ORANGE);
        batch.band(housing, (3.95, 0.24), (5.32, 0.), [39, 80, 105]);
        batch.band(housing, (5.32, 0.), (5.58, 0.), PEARL);
        batch.bar(
            bridge.with_y(7.),
            bridge.with_y(10.),
            Vec3::X,
            [0.18, 0.18],
            SLATE,
        );
        batch.bar(
            bridge.with_y(8.83) - Vec3::Z * 1.6,
            bridge.with_y(8.83) + Vec3::Z * 1.6,
            Vec3::X,
            [0.17, 0.21],
            SLATE,
        );
        for i in 0..3 {
            let z = (i as f32 * 6.25 - 9.62) * sign;
            for k in 0..(if i == 1 { 2 } else { 1 }) {
                let p = c + Vec3::new(0., 2.72 + k as f32 * 2.58, z);
                let paint = [BLUE, [183, 75, 49], SLATE, ORANGE][(i + 2 * k) % 4];
                batch.bar(
                    p - Vec3::Z * 3.,
                    p + Vec3::Z * 3.,
                    Vec3::X,
                    [2.58, 6.7],
                    paint,
                );
                for j in -7..=7 {
                    let rib = p + Vec3::new(-3.36 * sign, 0., j as f32 * 0.39);
                    batch.face(
                        [
                            rib - Vec3::Z * sign * 0.038 - Vec3::Y * 1.18,
                            rib + Vec3::Z * sign * 0.038 - Vec3::Y * 1.18,
                            rib + Vec3::Z * sign * 0.038 + Vec3::Y * 1.18,
                            rib - Vec3::Z * sign * 0.038 + Vec3::Y * 1.18,
                        ],
                        INK,
                    );
                }
            }
        }
    }
    batch
}
