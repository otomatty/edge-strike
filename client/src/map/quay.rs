//! 回廊から見える港の水面と、海側の防護窓の寸法。地形は従来どおり一枚の壁として扱う。
use super::{Aabb, HarborMaterials};
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

pub(super) const SILL: f32 = 0.91;
pub(super) const LINTEL: f32 = 3.36;

pub(super) fn has_windows(bounds: Aabb) -> bool {
    let size = bounds.max - bounds.min;
    size.z > size.x && size.y > LINTEL && size.z > 20.
}

/// 各開口の奥行き方向の両端。外壁と窓枠で同じ区間を使う。
pub(super) fn spans(bounds: Aabb) -> impl Iterator<Item = (f32, f32)> {
    let middle = (bounds.max.z + bounds.min.z) * 0.5;
    let count = ((bounds.max.z - bounds.min.z) / 17.).round() as i32;
    (0..count).map(move |i| {
        let center = middle + (i as f32 - (count - 1) as f32 * 0.5) * 6.7;
        (center - 2.8, center + 2.8)
    })
}

pub(super) fn wall(bounds: Aabb) -> Vec<Aabb> {
    let lo = bounds.min;
    let hi = bounds.max;
    let mut parts = vec![
        Aabb::from_min_max(lo, hi.with_y(SILL)),
        Aabb::from_min_max(lo.with_y(LINTEL), hi),
    ];
    let pier = |a, b| Aabb::from_min_max(lo.with_y(SILL).with_z(a), hi.with_y(LINTEL).with_z(b));
    let mut start = lo.z;
    for (a, b) in spans(bounds) {
        parts.push(pier(start, a));
        start = b;
    }
    parts.push(pier(start, hi.z));
    parts
}

fn water() -> Mesh {
    // 見える岸際に格子を寄せ、霧の向こうは粗くする。両配置で陸になる部分は張らない。
    let coords: Vec<f32> = [-180., -100., -77., -63., -56., -52.]
        .into_iter()
        .chain((-32..=32).map(|n| n as f32 * 1.5))
        .chain([52., 56., 63., 77., 100., 180.])
        .collect();
    let stride = coords.len() as u32;
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    for (j, &z) in coords.iter().enumerate() {
        for (i, &x) in coords.iter().enumerate() {
            let (a, dx) = (x * 1.1 + z * 1.87).sin_cos();
            let (b, dz) = (z * 1.36 - x * 2.75).sin_cos();
            positions.push([x, -0.54 + 0.054 * a + 0.032 * b, z]);
            // 二方向の波の高さを微分して、視点に応じて空の映り方が変わるようにする。
            let n = Vec3::new(-0.059 * dx + 0.088 * dz, 1., -0.101 * dx - 0.044 * dz);
            normals.push(n.normalize().to_array());
            let tint = 0.91 + 0.07 * a + 0.095 * b;
            colors.push([0.28, tint, 0.94 * tint, 1.]);
            if i == 0 || j == 0 || (x > -24. && x <= 24. && z > -27. && z <= 27.) {
                continue;
            }
            let d = (j as u32) * stride + i as u32;
            indices.extend([d - stride - 1, d - 1, d, d - stride - 1, d, d - stride]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

pub(super) fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    paint: Res<HarborMaterials>,
) {
    // 港の環境マップと既存の反射材質を共用。水面専用のカメラや描画パスは不要。
    commands.spawn((
        Mesh3d(meshes.add(water())),
        MeshMaterial3d(paint.glass.clone()),
        NotShadowCaster,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{MapDef, SolidLook, Surface, basin};
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn window_openings_leave_a_base_and_a_lintel_inside_each_wall() {
        let practice = MapDef::practice();
        let sides = practice
            .solids
            .iter()
            .filter(|s| s.look == SolidLook::Wall)
            .map(|s| s.aabb)
            .chain(
                basin::PARTS
                    .iter()
                    .filter(|s| s.surface == Surface::Seawall)
                    .map(|s| s.bounds),
            )
            .filter(|b| has_windows(*b))
            .collect::<Vec<_>>();
        assert_eq!(sides.len(), 4);
        for bounds in sides {
            let parts = wall(bounds);
            for p in &parts {
                assert!(
                    p.max.cmpgt(p.min).all()
                        && p.min.cmpge(bounds.min).all()
                        && p.max.cmple(bounds.max).all()
                );
            }
            for (a, b) in spans(bounds) {
                for p in &parts {
                    if p.min.z < b && p.max.z > a {
                        assert!(p.max.y <= SILL || p.min.y >= LINTEL);
                    }
                }
            }
        }
    }

    #[test]
    fn sea_faces_up_outside_the_shared_dock() {
        let sea = water();
        let Some(VertexAttributeValues::Float32x3(points)) =
            sea.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!()
        };
        let Indices::U32(indices) = sea.indices().unwrap() else {
            panic!()
        };
        assert!(indices.len() < 10_000 * 3);
        for triangle in indices.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|i| Vec3::from_array(points[i as usize]));
            assert!((b - a).cross(c - a).y > 0.);
            let center = (a + b + c) / 3.;
            assert!(center.y < 0. && (center.x.abs() > 24. || center.z.abs() > 27.));
        }
    }
}
