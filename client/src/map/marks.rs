//! 港の表示と排水口。固定物の表示は配置別にまとめ、小物の表示は LOD ごとに追従させる。
use super::{HarborMaterials, Layout, MapDef, SolidLook, Surface, basin};
use bevy::{asset::RenderAssetUsages, light::NotShadowCaster, mesh::PrimitiveTopology, prelude::*};

/// tools/maps/harbor/marks.py の左上から右に読む。
#[derive(Clone, Copy)]
pub(super) enum Mark {
    Hazard,
    Drain,
    Gantry,
    Cargo,
    One,
    Two,
    Vent,
    Windows,
    OtherGantry,
    OtherCargo,
}

#[derive(Default)]
pub(super) struct Sheet {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    coords: Vec<[f32; 2]>,
}

impl Sheet {
    /// 右と上のベクトルの長さは実寸。裏面は描画しない。
    pub(super) fn panel(&mut self, mark: Mark, center: Vec3, right: Vec3, up: Vec3) {
        let n = right.cross(up).normalize();
        let center = center + n * 0.004;
        // 2 段目だけは識別番号違いがあるため、セルを上下に分ける。
        let (cell, offset, height) = match mark {
            Mark::OtherGantry => (Mark::Gantry as usize, 128, 112.),
            Mark::OtherCargo => (Mark::Cargo as usize, 128, 112.),
            Mark::Gantry | Mark::Cargo => (mark as usize, 0, 112.),
            _ => (mark as usize, 0, 240.),
        };
        let start = Vec2::new(
            (cell % 2 * 512 + 8) as f32,
            (cell / 2 * 256 + 8 + offset) as f32,
        );
        for (u, v) in [(0., 0.), (0., 1.), (1., 0.), (1., 0.), (0., 1.), (1., 1.)] {
            let p = center + (u - 0.5) * right + (0.5 - v) * up;
            self.positions.push(p.to_array());
            self.normals.push(n.to_array());
            self.coords
                .push(((start + Vec2::new(u * 496., v * height)) / 1024.).to_array());
        }
    }

    pub(super) fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.coords)
    }

    /// GLB の原点は底面中心。近距離では波板の隆起、最遠の LOD では箱の表面に載せる。
    pub(super) fn freight(level: u8, other: bool) -> Mesh {
        let mut sheet = Sheet::default();
        let depth = if level == 2 { 1.23 } else { 1.203 };
        let label = if other { Mark::OtherCargo } else { Mark::Cargo };
        for sign in [-1., 1.] {
            let face = Vec3::Z * (sign * depth);
            let right = Vec3::X * sign;
            sheet.panel(
                label,
                face - 1.78 * right + Vec3::Y * 1.87,
                right * 1.3,
                Vec3::Y * 0.67,
            );
            sheet.panel(
                Mark::Hazard,
                face + 2.28 * right + Vec3::Y * 2.26,
                right * 0.96,
                Vec3::Y * 0.19,
            );
        }
        sheet.mesh()
    }

    fn basin(&mut self) {
        for part in basin::PARTS {
            let lo = part.bounds.min;
            let hi = part.bounds.max;
            let center = (lo + hi) * 0.5;
            let size = hi - lo;
            match part.surface {
                Surface::Crane if lo.y > 5. => {
                    for sign in [-1., 1.] {
                        let face = center + Vec3::Z * (sign * size.z * 0.5);
                        if size.x > 4. {
                            let mark = if center.x < 0. {
                                Mark::Gantry
                            } else {
                                Mark::OtherGantry
                            };
                            self.panel(mark, face, Vec3::X * sign * 2.1, Vec3::Y * 0.67);
                            for end in [-1., 1.] {
                                self.panel(
                                    Mark::Hazard,
                                    face + Vec3::X * (end * (size.x * 0.5 - 1.04)),
                                    Vec3::X * sign * 2.,
                                    Vec3::Y * size.y,
                                );
                            }
                        } else {
                            self.panel(
                                Mark::Hazard,
                                face - Vec3::Y * 0.2,
                                Vec3::X * sign * size.x,
                                Vec3::Y * 0.27,
                            );
                        }
                    }
                }
                Surface::Blue | Surface::Orange if lo.y == 0. => {
                    let front = if size.x > 2. {
                        -center.z.signum()
                    } else {
                        center.z.signum()
                    };
                    let mark = if part.surface == Surface::Blue {
                        Mark::One
                    } else {
                        Mark::Two
                    };
                    // 背後の大扉は照明の少し下まで。中央の小扉は正面いっぱいに貼る。
                    let height = size.y.min(2.52);
                    let face = center.with_y(height * 0.5) + Vec3::Z * (front * size.z * 0.5);
                    self.panel(
                        mark,
                        face,
                        Vec3::X * front * size.x.min(2.9),
                        Vec3::Y * height,
                    );
                }
                Surface::Deck => {
                    // 各段の立ち上がり。歩ける上面や隣の段に表示を張り出さない。
                    let inner = -center.x.signum();
                    let face = center.with_x(center.x + inner * size.x * 0.5);
                    if size.z > 6. {
                        for z in [-4., 0., 4.] {
                            self.panel(
                                Mark::Vent,
                                face + Vec3::Z * z,
                                -Vec3::Z * inner * 2.,
                                Vec3::Y * 0.66,
                            );
                        }
                    } else {
                        let front = center.z.signum();
                        for x in [lo.x + 0.78, hi.x - 0.78] {
                            self.panel(
                                Mark::Hazard,
                                Vec3::new(x, hi.y - 0.12, center.z + front * size.z * 0.5),
                                Vec3::X * front * 1.4,
                                Vec3::Y * 0.19,
                            );
                        }
                    }
                }
                Surface::Frame if lo.y == 0. => {
                    for sign in [-1., 1.] {
                        let side = center + Vec3::X * (sign * size.x * 0.5);
                        self.panel(
                            Mark::Vent,
                            side + Vec3::Y * 0.25,
                            Vec3::NEG_Z * (sign * 1.6),
                            Vec3::Y * 0.83,
                        );
                        self.panel(
                            Mark::Hazard,
                            side - Vec3::Y * 1.18,
                            Vec3::NEG_Z * (sign * 2.4),
                            Vec3::Y * 0.18,
                        );
                    }
                }
                Surface::Frame if size.y > 4. => {
                    for sign in [-1., 1.] {
                        self.panel(
                            Mark::Hazard,
                            Vec3::new(center.x, lo.y + 0.55, center.z + sign * size.z * 0.5),
                            Vec3::X * sign * size.x,
                            Vec3::Y * 0.16,
                        );
                    }
                }
                _ => {}
            }
        }
        for sign in [-1., 1.] {
            for x in [-2.12, 2.12] {
                self.panel(
                    Mark::Drain,
                    Vec3::new(x, 0., sign * 6.5),
                    Vec3::Z * 1.6,
                    Vec3::X * 0.36,
                );
            }
        }
    }

    pub(super) fn warehouse(&mut self, x: f32, roof: f32, z: f32, facing: f32) {
        for row in 0..(roof / 3.) as i32 {
            self.panel(
                Mark::Windows,
                Vec3::new(x, roof - 1.5 - row as f32 * 3., z),
                Vec3::X * (7.3 * facing),
                Vec3::Y * 1.74,
            );
        }
    }
}

pub(super) fn spawn(
    mut commands: Commands,
    map: Res<MapDef>,
    paint: Res<HarborMaterials>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let mut practice = Sheet::default();
    for beam in map
        .solids
        .iter()
        .filter(|solid| solid.look == SolidLook::Beam)
    {
        let lo = beam.aabb.min;
        let hi = beam.aabb.max;
        for sign in [-1., 1.] {
            let z = if sign > 0. { hi.z } else { lo.z };
            for x in [lo.x + 0.5, hi.x - 0.5] {
                practice.panel(
                    Mark::Hazard,
                    Vec3::new(x, (lo.y + hi.y) * 0.5, z),
                    Vec3::X * sign,
                    Vec3::Y * (hi.y - lo.y),
                );
            }
        }
    }
    for x in [-3., 3.] {
        for z in [-26., -18., -10., -2., 6.] {
            practice.panel(
                Mark::Drain,
                Vec3::new(x, 0., z),
                Vec3::Z * 1.4,
                Vec3::X * 0.34,
            );
        }
    }
    let mut duel = Sheet::default();
    duel.basin();
    for (layout, sheet) in [
        (Layout::Practice, practice),
        (Layout::Duel(basin::Arena::Basin), duel),
    ] {
        commands.spawn((
            layout,
            Mesh3d(meshes.add(sheet.mesh())),
            MeshMaterial3d(paint.marks.clone()),
            NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_face_out_and_stay_inside_their_own_atlas_region() {
        let mut sheet = Sheet::default();
        let mut rectangles = Vec::new();
        for mark in [
            Mark::Hazard,
            Mark::Drain,
            Mark::Gantry,
            Mark::OtherGantry,
            Mark::Cargo,
            Mark::OtherCargo,
            Mark::One,
            Mark::Two,
            Mark::Vent,
            Mark::Windows,
        ] {
            let offset = sheet.positions.len();
            sheet.panel(mark, Vec3::ZERO, Vec3::Z * 2., Vec3::X);
            let coords = &sheet.coords[offset..];
            let lo = Vec2::from_array(coords[0]);
            let hi = Vec2::from_array(coords[5]);
            assert!(lo.cmpgt(Vec2::ZERO).all() && hi.cmplt(Vec2::ONE).all());
            assert!(lo.cmplt(hi).all());
            for &(min, max) in &rectangles {
                assert!(hi.cmplt(min).any() || lo.cmpgt(max).any());
            }
            rectangles.push((lo, hi));
            for &face in sheet.positions[offset..].as_chunks::<3>().0 {
                let [a, b, c] = face.map(Vec3::from_array);
                assert!((b - a).cross(c - a).dot(Vec3::Y) > 0.);
                assert!(a.y > 0. && a.y < 0.01);
            }
        }
    }
}
