//! 衝突形状を持たない港の遠景と、練習場の吊り具。
use super::{HarborMaterials, Layout, MapDef, SolidLook, Surface, basin, marks, texture};
use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::VertexAttributeValues,
    prelude::*,
};
use std::collections::HashMap;

/// 細かい桁や支柱は材質ごとに集め、部品数に比例して描画要求を増やさない。
#[derive(Default)]
struct Scenery {
    groups: HashMap<Handle<StandardMaterial>, Mesh>,
}

impl Scenery {
    fn foundation(&mut self, bounds: super::Aabb, color: &Handle<StandardMaterial>) {
        let c = (bounds.min + bounds.max) * 0.5;
        let extent = bounds.max - bounds.min;
        self.block([c.x, -0.66, c.z], [extent.x, 1.31, extent.z], color, 0.);
    }

    fn block(
        &mut self,
        pos: [f32; 3],
        size: [f32; 3],
        color: &Handle<StandardMaterial>,
        tilt: f32,
    ) {
        let mut mesh = Mesh::from(Cuboid::from_size(Vec3::from_array(size)));
        texture::project(&mut mesh, 2.4);
        let mesh = mesh
            .rotated_by(Quat::from_rotation_z(tilt))
            .translated_by(Vec3::from_array(pos));
        self.add(color, mesh);
    }

    fn add(&mut self, color: &Handle<StandardMaterial>, mesh: Mesh) {
        if let Some(group) = self.groups.get_mut(color) {
            group.merge(&mesh).expect("遠景の直方体の頂点形式は共通");
        } else {
            self.groups.insert(color.clone(), mesh);
        }
    }
}

/// 照明が変わらない遠景は面ごとの色を起動時に決める。全ての色に一つの材質を使う。
fn harbor(paint: &HarborMaterials, facing: f32) -> Scenery {
    let mut view = Scenery::default();
    let steel = [56, 77, 90];
    let ochre = [243, 161, 57];
    let glass = [37, 66, 83];
    let mut block = |pos: [f32; 3], size: [f32; 3], [r, g, b]: [u8; 3], tilt: f32| {
        let mut mesh = Mesh::from(Cuboid::from_size(Vec3::from_array(size)));
        texture::project(&mut mesh, 3.8);
        mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
        let mut mesh = mesh
            .rotated_by(Quat::from_rotation_z(tilt))
            .translated_by(Vec3::from_array(pos));
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            unreachable!()
        };
        let base = Color::srgb_u8(r, g, b).to_linear();
        let colors: Vec<_> = normals
            .iter()
            .map(|&n| {
                let normal = Vec3::from_array(n);
                let sun = normal.dot(-super::SUN_DIRECTION).max(0.);
                let sky = 0.86 + 0.47 * normal.y;
                [
                    base.red * (0.63 * sky + sun),
                    base.green * (0.72 * sky + 0.89 * sun),
                    base.blue * (0.91 * sky + 0.8 * sun),
                    1.,
                ]
            })
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        view.add(&paint.distant, mesh);
    };
    let mut facades = marks::Sheet::default();
    // 倉庫の窓面と窓枠を同じ位置から組み立てる。
    let z = if facing > 0. { -55. } else { 42. };
    // 倉庫とクレーンを対岸の埠頭につなぐ。海面より下まで基礎を延ばす。
    block([0., -0.7, z], [99., 1.4, 20.], steel, 0.);
    block([0., -0.12, z + 10. * facing], [99., 0.24, 0.22], ochre, 0.);
    if facing > 0. {
        for x in [-37., 37.] {
            block([x, -0.7, -31.5], [14., 1.4, 27.], steel, 0.);
            block([x, -0.10, -18.], [14., 0.2, 0.25], ochre, 0.);
        }
    }
    for i in -5i32..=5 {
        let x = i as f32 * 8.;
        let height = 9. + (i * 7).rem_euclid(11) as f32;
        let front = z + 3. * facing;
        let wall = [[106, 120, 126], [127, 121, 107], [82, 103, 111]][i.rem_euclid(3) as usize];
        block([x, height / 2., z], [7.6, height, 6.], wall, 0.);
        facades.warehouse(x, height, front, facing);
        block([x, height, z], [7.9, 0.33, 6.3], glass, 0.);
        block([x - 2., height + 0.62, z], [2.1, 1.24, 2.], steel, 0.);
        if i % 3 == 0 {
            for dx in [1.0, 2.0] {
                block([x + dx, height + 1.8, z], [0.45, 3.6, 0.45], steel, 0.);
                block([x + dx, height + 3.35, z], [0.5, 0.4, 0.5], ochre, 0.);
            }
        }
    }
    for (x, z, h, sign) in [
        (-33., -31., 19., 1.),
        (33., -21., 15., -1.),
        (-11., -48., 23., 1.),
        (11., 34., 19., -1.),
    ] {
        if facing * z > 0. {
            continue;
        }
        // 柱の間の筋交いと頂部の標識灯は輪郭で見せる。
        for j in 1..((h - 1.) / 3.) as i32 {
            let tilt = if j % 2 == 0 {
                std::f32::consts::FRAC_PI_4
            } else {
                -std::f32::consts::FRAC_PI_4
            };
            block([x, 3. * j as f32 + 1.5, z], [4.3, 0.2, 0.38], steel, tilt);
        }
        block([x, h + 6.24, z], [0.43, 0.46, 0.43], [255, 81, 41], 0.);
        for dx in [-1.5, 1.5] {
            block([x + dx, h / 2., z], [0.7, h, 1.], steel, 0.);
        }
        block([x, h, z], [5., 2., 3.], ochre, 0.);
        block([x + sign * 5., h + 1.5, z], [22., 0.75, 1.], ochre, 0.);
        block([x, h + 3., z], [0.45, 6., 0.45], steel, 0.);
        block(
            [x + sign * 6., h + 3.7, z],
            [13., 0.18, 0.2],
            steel,
            -sign * 0.33,
        );
        // 桁のトラスと吊り索。遠景だけの構造で、プレイ領域の中に柱は追加しない。
        block([x + sign * 5., h + 0.20, z], [21.8, 0.13, 0.86], ochre, 0.);
        for j in 0..18 {
            let offset = j as f32 * 1.2 - 5.2;
            let angle = if j % 2 == 0 { 0.66 } else { -0.66 };
            block(
                [x + sign * offset, h + 0.68, z],
                [1.56, 0.115, 0.5],
                ochre,
                angle * sign,
            );
        }
        block([x, h + 0.18, z + facing * 1.55], [3., 1.25, 0.3], glass, 0.);
        for dx in [-0.85, 0., 0.85] {
            block(
                [x + dx, h + 0.18, z + facing * 1.7],
                [0.10, 1.27, 0.1],
                ochre,
                0.,
            );
        }
        let tip = x + sign * 13.;
        for dx in [-1.4, 1.4] {
            block([tip + dx, h - 1., z], [0.08, 5., 0.08], steel, 0.);
        }
        block([tip, h - 3.37, z], [4.32, 0.27, 2.23], ochre, 0.);
        block([tip, h - 4.5, z], [4., 2., 2.], steel, 0.);
        for j in -5..=5 {
            block(
                [tip + j as f32 * 0.35, h - 4.5, z + facing * 1.01],
                [0.10, 1.96, 0.09],
                glass,
                0.,
            );
        }
    }
    view.groups.insert(paint.marks.clone(), facades.mesh());
    view
}

/// 元の梁の位置に合わせて細い吊り索を渡す。支柱は練習場の外に置く。
fn rig(map: &MapDef, paint: &HarborMaterials) -> Scenery {
    let mut view = Scenery::default();
    let steel = &paint.surfaces[&Surface::Frame];
    let ochre = &paint.surfaces[&Surface::Crane];
    if let Some(floor) = map.solids.iter().find(|part| part.look == SolidLook::Floor) {
        view.foundation(floor.aabb, steel);
    }
    for i in -7..=7 {
        let z = i as f32 * 5. - 8.;
        for x in [-27.56, 27.56] {
            if !(-2..=2).contains(&i) {
                view.block([x, 2., z], [0.07, 4., 0.4], steel, 0.);
            }
            view.block([x, 4., z], [0.12, 0.25, 5.], ochre, 0.);
        }
    }
    for beam in map
        .solids
        .iter()
        .filter(|solid| solid.look == SolidLook::Beam)
    {
        let top = beam.aabb.max.y;
        let center = (beam.aabb.min + beam.aabb.max) * 0.5;
        let z = center.z;
        for x in [-28.7, 28.7] {
            view.block([x, 5.5, z], [0.8, 11., 1.5], steel, 0.);
        }
        view.block([0., 11., z], [58.4, 0.62, 1.55], ochre, 0.);
        view.block([center.x, 10.42, z], [4.2, 0.55, 1.45], steel, 0.);
        for x in [beam.aabb.min.x + 0.3, beam.aabb.max.x - 0.3] {
            view.block(
                [x, (top + 10.15) * 0.5, z],
                [0.032, 10.15 - top, 0.032],
                steel,
                0.,
            );
        }
    }
    view
}

/// 既存の部材の表面に見切り材と窓枠を付ける。衝突配置の寸法をそのまま使う。
fn trim(paint: &HarborMaterials) -> Scenery {
    let mut view = Scenery::default();
    let steel = &paint.surfaces[&Surface::Frame];
    let ochre = &paint.surfaces[&Surface::Crane];
    let rim = &paint.glass;
    for part in basin::PARTS {
        let lo = part.bounds.min;
        let hi = part.bounds.max;
        let c = (lo + hi) * 0.5;
        let size = hi - lo;
        match part.surface {
            Surface::Floor => view.foundation(part.bounds, steel),
            Surface::Light => {
                // 作業灯は上下に縁を、クレーンの運転室には窓の縦桟も付ける。
                for y in [lo.y, hi.y] {
                    view.block(
                        [c.x, y, c.z],
                        [size.x + 0.048, 0.049, size.z + 0.026],
                        steel,
                        0.,
                    );
                }
                let divisions = if hi.y > 8. { 3 } else { size.x.ceil() as i32 };
                for i in 0..=divisions {
                    let x = lo.x + size.x * i as f32 / divisions as f32;
                    view.block([x, c.y, c.z], [0.038, size.y, size.z + 0.032], steel, 0.);
                }
            }
            Surface::Frame if lo.y == 0. => {
                for x in [lo.x + 0.04, hi.x - 0.04] {
                    for z in [lo.z + 0.04, hi.z - 0.04] {
                        view.block([x, c.y, z], [0.115, size.y, 0.115], rim, 0.);
                        view.block([x, 0.24, z], [0.125, 0.46, 0.125], ochre, 0.);
                    }
                }
                view.block(
                    [c.x, hi.y - 0.09, c.z],
                    [size.x + 0.05, 0.13, size.z + 0.05],
                    rim,
                    0.,
                );
            }
            Surface::Frame if size.y > 4. => {
                for y in [lo.y + 0.09, hi.y - 0.09] {
                    view.block([c.x, y, c.z], [size.x + 0.06, 0.18, size.z + 0.06], rim, 0.);
                }
            }
            Surface::Deck if size.z < 6. => {
                let z = c.z + c.z.signum() * (size.z * 0.5 - 0.04);
                view.block([c.x, hi.y - 0.012, z], [size.x, 0.033, 0.1], ochre, 0.);
            }
            Surface::Seawall if size.z > size.x => {
                let x = c.x - c.x.signum() * (size.x * 0.5 - 0.01);
                view.block([x, hi.y - 0.09, c.z], [0.072, 0.18, size.z], steel, 0.);
                for j in -6..=6 {
                    if (-2..=2).contains(&j) {
                        continue;
                    }
                    view.block(
                        [x, c.y, c.z + 4. * j as f32],
                        [0.06, size.y, 0.16],
                        steel,
                        0.,
                    );
                }
            }
            _ => {}
        }
    }
    view
}

pub(super) fn spawn(
    mut commands: Commands,
    map: Res<MapDef>,
    mut meshes: ResMut<Assets<Mesh>>,
    paint: Res<HarborMaterials>,
) {
    // 港の前後は別々の境界箱にして、カメラの後ろ側を描かずに済むようにする。
    for (layout, view) in [
        (None, harbor(&paint, 1.)),
        (None, harbor(&paint, -1.)),
        (Some(Layout::Duel(basin::Arena::Basin)), trim(&paint)),
        (Some(Layout::Practice), rig(&map, &paint)),
    ] {
        for (material, mut mesh) in view.groups {
            mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
            let mut entity = commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material),
                NotShadowCaster,
            ));
            if let Some(layout) = layout {
                entity.insert(layout);
            } else {
                entity.insert((Layout::InnerPort, NotShadowReceiver));
            }
        }
    }
}
