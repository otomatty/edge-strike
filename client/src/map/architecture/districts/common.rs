//! 立体の縁取り、建物の腰壁、地区の外周、水面の向こうの街並み。
use super::*;
use std::f32::consts::TAU;

impl Batch {
    /// 二つの断面を結ぶ。円柱の向きに対して軸が平行にならない基底を選ぶ。
    pub(super) fn tube(&mut self, a: Vec3, b: Vec3, radii: [f32; 2], sides: usize, paint: Paint) {
        let n = (b - a).normalize();
        let u = n.any_orthonormal_vector();
        let v = n.cross(u);
        let unit = |i: usize| {
            let (sin, cos) = (TAU * i as f32 / sides as f32).sin_cos();
            u * cos + v * sin
        };
        for i in 0..sides {
            let p = unit(i);
            let q = unit((i + 1) % sides);
            self.face(
                [
                    a + p * radii[0],
                    a + q * radii[0],
                    b + q * radii[1],
                    b + p * radii[1],
                ],
                paint,
            );
        }
    }

    /// 円盤または輪。円周上の隣り合う2点の間だけを張り、中心の穴を保つ。
    pub(super) fn disc(&mut self, c: Vec3, n: Vec3, inner: f32, r: f32, paint: Paint) {
        let u = n.any_orthonormal_vector();
        let v = n.cross(u);
        let rim = |i| {
            let (sin, cos) = (TAU * i as f32 / 32.).sin_cos();
            u * cos + v * sin
        };
        for i in 0..32 {
            let a = rim(i);
            let b = rim((i + 1) % 32);
            if inner > 0. {
                self.face([c + a * inner, c + a * r, c + b * r, c + b * inner], paint);
            } else {
                self.face([c, c + a * r, c + b * r], paint);
            }
        }
    }

    pub(super) fn top(&mut self, c: Vec3, w: f32, d: f32, paint: Paint) {
        let x = Vec3::X * (w * 0.5);
        let z = Vec3::Z * (d * 0.5);
        self.face([c - x - z, c - x + z, c + x + z, c + x - z], paint);
    }
}

impl Side {
    pub(super) fn outward(self) -> Vec3 {
        self.right.cross(Vec3::Y)
    }
}

impl District {
    pub(super) fn sill(&mut self, p: Plan, h: f32, accent: Paint) {
        let steel = &mut self.frame.steel;
        steel.band(p, (0., 0.), (0.17, 0.), INK);
        self.masonry.band(p, (0.17, 0.), (h - 0.18, 0.), PEARL);
        steel.band(p, (h - 0.18, 0.), (h - 0.03, 0.), accent);
        steel.band(p, (h - 0.03, 0.), (h, 0.055), SLATE);
    }

    pub(super) fn boardwalk(&mut self, arena: Arena, floor: Aabb, accent: Paint) {
        let extent = floor.max;
        let steel = &mut self.frame.steel;
        // 沿岸の排水溝、誘導帯、起点に近い短い二重線。描画面を壁の内側に収める。
        for side in [-1., 1.] {
            let edge = side * (extent.x - 1.6);
            steel.top(Vec3::new(edge, 0.005, 0.), 0.085, extent.z * 2. - 3., PEARL);
            let end = extent.z as i32 / 8;
            for slot in -end + 1..end {
                self.frame.marks.panel(
                    Mark::Drain,
                    Vec3::new(edge - side * 0.66, 0., slot as f32 * 8.),
                    Vec3::Z * 1.5,
                    Vec3::X * 0.7,
                );
            }
            for start in arena.site().spawns {
                let z = start.position.z;
                let shift = Vec3::new(side * 2.5, 0.005, z);
                steel.top(shift, 0.12, 6.4, accent);
                steel.top(shift - Vec3::X * side * 0.2, 0.055, 6.4, WHITE);
                for i in 0..4 {
                    steel.top(
                        shift + Vec3::new(-side * 0.55, 0., (i as f32 * 0.26 + 1.94) * z.signum()),
                        0.45,
                        0.12,
                        WHITE,
                    );
                }
            }
            match arena {
                Arena::Market => {
                    for row in -10..=10 {
                        let z = row as f32 * 4.;
                        for x in [2.1, 20.3] {
                            steel.top(Vec3::new(side * x, 0.003, z), 0.11, 2.35, WHITE);
                            steel.top(Vec3::new(side * (x + 0.41), 0.003, z - 1.1), 0.7, 0.1, GOLD);
                        }
                    }
                }
                Arena::Grove => {
                    // 外周の散策路。園路の目地から少し浮かせ、長い区間を端まで示す。
                    steel.top(Vec3::new(side * 30.4, 0.005, 0.), 0.14, 84., SEA);
                    for row in -10..=10 {
                        let marker = Vec3::new(side * 30.77, 0.005, row as f32 * 4.);
                        steel.top(marker, 0.1, 1.9, WHITE);
                    }
                    let c = Vec3::Y * 0.005;
                    for r in [6.3, 8.6] {
                        steel.disc(c, Vec3::Y, r, r + 0.21, if r < 7. { SEA } else { WHITE });
                    }
                    for i in 0..16 {
                        let (s, co) = (i as f32 * TAU / 16.).sin_cos();
                        let v = Vec3::new(s, 0., co);
                        let w = Vec3::Y.cross(v) * 0.07;
                        if side > 0. {
                            steel.face(
                                [
                                    c + v * 7.7 - w,
                                    c + v * 8.5 - w,
                                    c + v * 8.5 + w,
                                    c + v * 7.7 + w,
                                ],
                                WHITE,
                            );
                        }
                    }
                    for i in 0..9 {
                        let x = side * (i as f32 * 4.4 + 4.);
                        steel.top(
                            Vec3::new(x, 0.003, 0.),
                            0.053,
                            extent.z * 2. - 3.,
                            [152, 178, 165],
                        );
                        steel.top(
                            Vec3::new(0., 0.002, side * (6. + i as f32 * 5.)),
                            extent.x * 2. - 3.,
                            0.05,
                            [152, 178, 165],
                        );
                    }
                }
                Arena::Plant => {
                    for x in [4.3, 24.6] {
                        steel.top(
                            Vec3::new(side * x, 0.004, 0.),
                            0.17,
                            extent.z * 2. - 5.,
                            GOLD,
                        );
                        for row in -16..=16 {
                            steel.top(
                                Vec3::new(side * (x + 0.36), 0.003, row as f32 * 4.),
                                0.09,
                                2.34,
                                WHITE,
                            );
                        }
                    }
                }
                _ => unreachable!(),
            }
        }
    }

    pub(super) fn bulwark(&mut self, p: Plan, accent: Paint) {
        let steel = &mut self.frame.steel;
        let inward = -p.origin.normalize();
        let side = p
            .sides()
            .into_iter()
            .find(|s| s.outward().dot(inward) > 0.9)
            .unwrap();
        steel.face(side.panel(0., 0.16, side.width, 0.32, 0.004), INK);
        steel.face(side.panel(0., 0.52, side.width, 0.17, 0.005), accent);
        steel.face(side.panel(0., 4.23, side.width, 0.43, 0.006), accent);
        steel.bar(
            side.point(-side.width * 0.5, 4.77, 0.05),
            side.point(side.width * 0.5, 4.77, 0.05),
            inward,
            [0.18, 0.3],
            SLATE,
        );
        let count = (side.width / 6.).floor() as usize;
        for i in 0..count {
            let x = ((i as f32 + 0.5) / count as f32 - 0.5) * side.width;
            if inward.x == 0. || x.abs() > side.width * 0.25 {
                steel.face(side.panel(x, 2.35, 0.31, 4.7, 0.013), SLATE);
                steel.face(side.panel(x, 3.85, 0.79, 0.39, 0.02), INK);
                self.frame
                    .lights
                    .face(side.panel(x, 3.85, 0.67, 0.13, 0.03), LAMP);
            }
        }
    }

    pub(super) fn skyline(&mut self, arena: Arena, size: Vec3, low: bool) {
        let f = &mut self.frame;
        for (index, facing) in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z]
            .into_iter()
            .enumerate()
        {
            let along = facing.cross(Vec3::Y);
            let edge = facing.dot(size).abs();
            let count = (along.dot(size).abs() / 13.).ceil() as i32;
            for i in -count..=count {
                let n = (i * 7 + index as i32 * 5).rem_euclid(13);
                let c = facing * (edge + 12. + n as f32) + along * (i as f32 * 13.);
                // 沖に開けた水路を残し、地区ごとに遠景の輪郭を変える。
                if arena == Arena::Plant && n % 3 == 0 {
                    offshore(&mut f.steel, c, along, facing, n as f32);
                    continue;
                }
                if n % 5 == 1 {
                    continue;
                }
                let hue = match arena {
                    Arena::Market => [[203, 145, 99], [171, 87, 56], [234, 207, 167]],
                    Arena::Grove => [[146, 179, 174], [217, 233, 221], [97, 158, 155]],
                    _ => [[99, 124, 146], [141, 158, 165], [75, 115, 123]],
                }[(n % 3) as usize];
                let h = 8. + (n as f32 * 1.36);
                let r = 4.25 + (n % 4) as f32 * 0.38;
                let d = Vec3::splat(r).with_y(0.);
                let p = Plan::new(Aabb::from_min_max(c - d, c + d + Vec3::Y * h), 0.53);
                f.steel.band(p, (0., 0.), (h, 0.), hue);
                f.steel.ends(p, 0., 0., SLATE);
                let top = c.with_y(h);
                if !low {
                    let front = -facing * (r + 0.02);
                    for j in 0..((h - 2.) / 3.) as usize {
                        f.marks.panel(
                            Mark::Windows,
                            (c + front).with_y(3.5 + j as f32 * 3.),
                            along * (r * 1.6),
                            Vec3::Y * 2.1,
                        );
                    }
                }
                match arena {
                    Arena::Market => {
                        let u = along * (r + 0.52);
                        let v = facing * (r + 0.63);
                        let center = top - Vec3::Y * 0.22;
                        f.steel.face(
                            [
                                center - u - v,
                                center - u + v,
                                center + u + v,
                                center + u - v,
                            ],
                            INK,
                        );
                        for side in [-1., 1.] {
                            let eave = (top + facing * side * (r + 0.63)).with_y(h - 0.22);
                            let ridge = top + Vec3::Y * 3.1;
                            let end = along * (r + 0.52) * side;
                            f.steel.face(
                                [eave + end, eave - end, ridge - end, ridge + end],
                                if n % 2 == 0 {
                                    [54, 100, 116]
                                } else {
                                    [147, 68, 46]
                                },
                            );
                            f.steel.face(
                                [
                                    eave + end,
                                    ridge + end,
                                    top + end - facing * side * (r + 0.63) - Vec3::Y * 0.22,
                                ],
                                hue,
                            );
                            f.steel
                                .bar(eave + end, eave - end, Vec3::Y, [0.28, 0.29], INK);
                        }
                    }
                    Arena::Grove => {
                        f.steel.band(p, (h, 0.), (h, -0.54), PEARL);
                        for j in 0..3 {
                            let t = j as f32;
                            let cap = h + t * 2.9;
                            let inset = t * 1.12;
                            f.steel
                                .band(p, (cap, inset - 0.54), (cap + 0.41, inset - 0.54), WHITE);
                            f.glazing.band(
                                p,
                                (cap + 0.41, inset - 0.54),
                                (cap + 2.37, inset + 0.31),
                                [53, 121, 132],
                            );
                            f.steel.band(
                                p,
                                (cap + 2.37, inset + 0.31),
                                (cap + 2.9, inset + 0.58),
                                [100, 148, 68],
                            );
                        }
                        f.steel
                            .disc(top + Vec3::Y * 8.7, Vec3::Y, 0., r - 2.4, PEARL);
                    }
                    Arena::Plant => {
                        f.steel.band(p, (h - 0.6, -0.17), (h, -0.17), GOLD);
                        for t in [-1., 1.] {
                            let base = top + along * 2.2 * t;
                            let v = Vec3::Y * (3.7 + n as f32 * 0.49);
                            f.steel.tube(base, base + v, [1.57, 0.94], 12, SLATE);
                            f.steel
                                .tube(base + v, base + v + Vec3::Y * 1.3, [0.94; 2], 12, RED);
                            f.steel.tube(
                                base + v + Vec3::Y * 1.3,
                                base + v + Vec3::Y * 2.5,
                                [0.94; 2],
                                12,
                                WHITE,
                            );
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
}

/// 海側の風車。場外なのでシルエットに必要な部材だけを残す。
fn offshore(batch: &mut Batch, foot: Vec3, right: Vec3, back: Vec3, phase: f32) {
    let top = foot.with_y(24. + phase);
    let hub = top - back * 2.4;
    batch.tube(foot, top, [1.1, 0.49], 10, PEARL);
    batch.tube(hub, top + back * 1.9, [0.86; 2], 12, WHITE);
    batch.disc(hub, -back, 0., 0.86, GOLD);
    for i in 0..3 {
        let (s, c) = (i as f32 * TAU / 3. + phase).sin_cos();
        let v = right * c + Vec3::Y * s;
        let w = -right * s + Vec3::Y * c;
        let m = hub + v * 12.;
        batch.face([hub, hub + v * 3. - w, m + 0.2 * w, m + 0.52 * w], WHITE);
        batch.face(
            [
                m + 0.2 * w,
                m + v * 1.3 + 0.33 * w,
                m + v * 1.3 + 0.58 * w,
                m + 0.52 * w,
            ],
            RED,
        );
    }
}
