//! 衝突形状を持たない港の遠景と、練習場の吊り具。
use super::{HarborMaterials, Layout, MapDef, SolidLook, Surface, marks, texture};
use bevy::{light::NotShadowCaster, prelude::*};
use std::collections::HashMap;

/// 細かい桁や支柱は材質ごとに集め、部品数に比例して描画要求を増やさない。
#[derive(Default)]
struct Scenery {
    groups: HashMap<Handle<StandardMaterial>, Mesh>,
}

impl Scenery {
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
        if let Some(group) = self.groups.get_mut(color) {
            group.merge(&mesh).expect("遠景の直方体の頂点形式は共通");
        } else {
            self.groups.insert(color.clone(), mesh);
        }
    }
}

fn harbor(paint: &HarborMaterials) -> Scenery {
    let mut view = Scenery::default();
    let steel = &paint.surfaces[&Surface::Frame];
    let ochre = &paint.surfaces[&Surface::Crane];
    let glass = &paint.glass;
    let mut facades = marks::Sheet::default();
    // 両陣地から見える倉庫街。実際の窓面と窓枠は同じ位置から組み立てる。
    for (z, facing) in [(-46., 1.), (37., -1.)] {
        for i in -5i32..=5 {
            let x = i as f32 * 8.;
            let height = 6. + (i * 7).rem_euclid(11) as f32;
            let front = z + 3. * facing;
            view.block([x, height / 2., z], [7.6, height, 6.], steel, 0.);
            facades.warehouse(x, height, front, facing);
            view.block([x, height, z], [7.9, 0.33, 6.3], glass, 0.);
            view.block([x - 2., height + 0.62, z], [2.1, 1.24, 2.], steel, 0.);
            if i % 3 == 0 {
                for dx in [1.0, 2.0] {
                    view.block([x + dx, height + 1.8, z], [0.45, 3.6, 0.45], steel, 0.);
                    view.block([x + dx, height + 3.35, z], [0.5, 0.4, 0.5], ochre, 0.);
                }
            }
        }
    }
    for (x, z, h, sign) in [
        (-24., -24., 17., 1.),
        (23., -16., 13., -1.),
        (-11., -39., 20., 1.),
        (11., 29., 14., -1.),
    ] {
        for dx in [-1.5, 1.5] {
            view.block([x + dx, h / 2., z], [0.7, h, 1.], steel, 0.);
        }
        view.block([x, h, z], [5., 2., 3.], ochre, 0.);
        view.block([x + sign * 5., h + 1.5, z], [22., 0.75, 1.], ochre, 0.);
        view.block([x, h + 3., z], [0.45, 6., 0.45], steel, 0.);
        view.block(
            [x + sign * 6., h + 3.7, z],
            [13., 0.18, 0.2],
            steel,
            -sign * 0.33,
        );
        // 桁のトラスと吊り索。遠景だけの構造で、プレイ領域の中に柱は追加しない。
        view.block([x + sign * 5., h + 0.20, z], [21.8, 0.13, 0.86], ochre, 0.);
        for j in 0..18 {
            let offset = j as f32 * 1.2 - 5.2;
            let angle = if j % 2 == 0 { 0.66 } else { -0.66 };
            view.block(
                [x + sign * offset, h + 0.68, z],
                [1.56, 0.115, 0.5],
                ochre,
                angle * sign,
            );
        }
        view.block([x, h + 0.18, z + 1.55], [3., 1.25, 0.3], glass, 0.);
        let tip = x + sign * 13.;
        for dx in [-1.4, 1.4] {
            view.block([tip + dx, h - 1., z], [0.08, 5., 0.08], steel, 0.);
        }
        view.block([tip, h - 3.37, z], [4.32, 0.27, 2.23], ochre, 0.);
        view.block([tip, h - 4.5, z], [4., 2., 2.], steel, 0.);
        for j in -5..=5 {
            view.block(
                [tip + j as f32 * 0.35, h - 4.5, z + 1.01],
                [0.10, 1.96, 0.09],
                glass,
                0.,
            );
        }
    }
    for i in -5..=5 {
        let z = i as f32 * 5. - 8.;
        for x in [-19.56, 19.56] {
            view.block([x, 2., z], [0.07, 4., 0.4], steel, 0.);
            view.block([x, 4., z], [0.12, 0.25, 5.], ochre, 0.);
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
    for beam in map
        .solids
        .iter()
        .filter(|solid| solid.look == SolidLook::Beam)
    {
        let top = beam.aabb.max.y;
        let center = (beam.aabb.min + beam.aabb.max) * 0.5;
        let z = center.z;
        for x in [-20.7, 20.7] {
            view.block([x, 5.5, z], [0.8, 11., 1.5], steel, 0.);
        }
        view.block([0., 11., z], [42.4, 0.62, 1.55], ochre, 0.);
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

pub(super) fn spawn(
    mut commands: Commands,
    map: Res<MapDef>,
    mut meshes: ResMut<Assets<Mesh>>,
    paint: Res<HarborMaterials>,
) {
    for (layout, view) in [
        (None, harbor(&paint)),
        (Some(Layout::Practice), rig(&map, &paint)),
    ] {
        for (material, mesh) in view.groups {
            let mut entity = commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material),
                NotShadowCaster,
            ));
            if let Some(layout) = layout {
                entity.insert(layout);
            }
        }
    }
}
