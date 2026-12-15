//! 実寸基準の面投影と、配置から一度だけ計算する接地部分の陰影。
use bevy::{
    gltf::GltfMaterialName, mesh::VertexAttributeValues, prelude::*,
    world_serialization::WorldInstanceReady,
};
use edge_shared::{duel::basin::Surface, movement::Aabb};

use super::{PropScene, material::HarborMaterials};

/// 縦面では V を下向きにそろえ、どの面でも表から見た左右を保つ。
fn axes(normal: Vec3) -> (Vec3, Vec3) {
    let n = normal.abs();
    if n.y >= n.x.max(n.z) {
        (Vec3::X, Vec3::Z * normal.y.signum())
    } else if n.x > n.z {
        (Vec3::NEG_Z * normal.x.signum(), Vec3::NEG_Y)
    } else {
        (Vec3::X * normal.z.signum(), Vec3::NEG_Y)
    }
}

fn uv(position: Vec3, axes: (Vec3, Vec3), meters: f32) -> [f32; 2] {
    [position.dot(axes.0) / meters, position.dot(axes.1) / meters]
}

/// 直方体、床、白線は面ごとに頂点が独立しているため、接線を解析的に決められる。
pub(super) fn project(mesh: &mut Mesh, meters: f32) {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        return;
    };
    let (coords, tangents): (Vec<_>, Vec<_>) = points
        .iter()
        .zip(normals)
        .map(|(&point, &n)| {
            let basis = axes(Vec3::from_array(n));
            (
                uv(Vec3::from_array(point), basis, meters),
                basis.0.extend(-1.).to_array(),
            )
        })
        .unzip();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, coords);
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
}

fn contact(point: Vec3, bounds: &[Aabb]) -> f32 {
    let mut shadow: f32 = 0.;
    for b in bounds {
        if b.min.y > 0.05 || b.max.y < 0.1 {
            continue;
        }
        let nearest = point.clamp(b.min, b.max);
        let d2 = (nearest - point).xz().length_squared();
        if d2 < 1.44 {
            // 小物の底に密な影、その周りに薄い影を付ける。方角のある影は太陽光に任せる。
            let strength = (1. - d2 / 1.44).powi(2);
            shadow = shadow.max(strength * (0.24 + 0.36 / (1. + 22. * d2)));
        }
    }
    1. - shadow
}

fn pavement(bounds: Aabb, obstacles: &[Aabb]) -> Mesh {
    let extent = bounds.max - bounds.min;
    let middle = bounds.min + extent * 0.5;
    // 頂点色には約 1 m の格子で十分。細部は実寸の UV でテクスチャから読む。
    let splits = |length: f32| (length.ceil() as u32).saturating_sub(1);
    let mut mesh = Plane3d::default()
        .mesh()
        .size(extent.x, extent.z)
        .subdivisions_x(splits(extent.x))
        .subdivisions_z(splits(extent.z))
        .build()
        .translated_by(Vec3::new(middle.x, bounds.max.y, middle.z));
    project(&mut mesh, 6.);
    if let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    {
        let colors: Vec<_> = points
            .iter()
            .map(|&p| {
                let [x, _, z] = p;
                // タイルより大きな色むらで、同じ汚れが等間隔に続くのを抑える。
                let salt = 0.94 + (x * 0.69 + z * 0.4).sin() * (x * 0.24 - z * 0.8).cos() * 0.12;
                let value = contact(Vec3::from_array(p), obstacles) * salt;
                [value, value, value, 1.]
            })
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
    mesh
}

pub(super) fn structure(bounds: Aabb, surface: Surface, obstacles: &[Aabb]) -> Mesh {
    if surface == Surface::Floor {
        return pavement(bounds, obstacles);
    }
    let meters = match surface {
        Surface::Seawall => 4.,
        Surface::Stripe => 1.2,
        _ => 2.4,
    };
    let panel = |lo: Vec3, hi: Vec3| {
        let mut mesh = Mesh::from(Cuboid::from_size(hi - lo)).translated_by((lo + hi) * 0.5);
        project(&mut mesh, meters);
        if let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        {
            let colors: Vec<_> = positions
                .iter()
                .map(|&[_, y, _]| {
                    let grime = if surface == Surface::Stripe {
                        0.
                    } else {
                        (1. - y / 1.1).clamp(0., 1.)
                    };
                    [1. - 0.58 * grime, 1. - 0.48 * grime, 1. - 0.53 * grime, 1.]
                })
                .collect();
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        }
        mesh
    };
    // 水際だけを暗くし、高い壁の上端まで汚れが伸びないように分割する。
    if bounds.min.y < 0.05 && bounds.max.y > 1.1 {
        let mut lower = panel(bounds.min, bounds.max.with_y(1.1));
        lower
            .merge(&panel(bounds.min.with_y(1.1), bounds.max))
            .expect("上下の頂点形式は共通");
        lower
    } else {
        panel(bounds.min, bounds.max)
    }
}

/// 元の GLB は UV を持たない。曲面で隣り合う三角形の投影軸が違っても
/// 互いの UV を書き換えないようにし、隅の法線はモデリング時の値を残す。
fn project_prop(mesh: &mut Mesh, meters: f32) {
    mesh.duplicate_vertices();
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let mut coords = Vec::with_capacity(points.len());
    let mut colors = Vec::with_capacity(points.len());
    for &triangle in points.as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(Vec3::from_array);
        let basis = axes((b - a).cross(c - a));
        for position in [a, b, c] {
            coords.push(uv(position, basis, meters));
            let value = 0.63 + 0.37 * (position.y * 2.5).clamp(0., 1.);
            colors.push([value, value, value, 1.]);
        }
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, coords);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    if let Err(error) = mesh.generate_tangents() {
        warn!("港の小物の接線を作れませんでした: {error}");
    }
}

pub(super) fn finish_props(
    ready: On<WorldInstanceReady>,
    roots: Query<(), With<PropScene>>,
    children: Query<&Children>,
    mut parts: Query<(
        &Mesh3d,
        &GltfMaterialName,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
    paint: Res<HarborMaterials>,
) {
    if !roots.contains(ready.entity) {
        return;
    }
    for entity in children.iter_descendants(ready.entity) {
        let Ok((mesh, name, mut material)) = parts.get_mut(entity) else {
            continue;
        };
        let Some((finish, meters)) = paint.props.get(name.0.as_str()) else {
            continue;
        };
        // 同じ種類・LOD の全インスタンスでメッシュを共有する。
        if meshes
            .get(&mesh.0)
            .is_some_and(|m| !m.contains_attribute(Mesh::ATTRIBUTE_UV_0))
            && let Some(mut m) = meshes.get_mut(&mesh.0)
        {
            project_prop(&mut m, *meters);
        }
        material.0 = finish.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_walls_are_upright_and_all_six_faces_keep_their_scale() {
        for n in [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::NEG_X,
            Vec3::NEG_Y,
            Vec3::NEG_Z,
        ] {
            let basis = axes(n);
            assert_eq!(uv(basis.0 * 8., basis, 4.), [2., 0.]);
            assert_eq!(uv(basis.1 * 0.5, basis, 4.), [0., 0.125]);
            assert_eq!(-n.cross(basis.0), basis.1);
            if n.y == 0. {
                assert_eq!(basis.1, Vec3::NEG_Y);
            }
        }
    }

    #[test]
    fn contact_is_local_and_ignores_overhead_parts() {
        let low = Aabb::from_min_max(Vec3::ZERO, Vec3::ONE);
        let high = Aabb::from_min_max(Vec3::Y, Vec3::ONE + Vec3::Y);
        let next = Vec3::new(1.2, 0., 0.5);
        assert_eq!(contact(next, &[high]), 1.);
        assert_eq!(contact(Vec3::X * 3., &[low]), 1.);
        assert!(contact(Vec3::ZERO, &[low]) < contact(next, &[low]));
        assert!(contact(next, &[low]) < 1.);
    }

    #[test]
    fn pavement_limits_geometry_and_keeps_contact_shading() {
        let floor = Aabb::from_min_max(Vec3::new(-20., -0.2, -36.), Vec3::new(20., 0., 20.));
        let block = Aabb::from_min_max(Vec3::ZERO, Vec3::ONE);
        let mesh = pavement(floor, &[block]);
        assert!(mesh.count_vertices() <= 41 * 57);
        assert!(mesh.indices().unwrap().len() <= 40 * 56 * 6);
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!()
        };
        assert_eq!(colors.len(), mesh.count_vertices());
        assert!(colors.iter().any(|c| c[0] < 0.5));
        assert!(colors.iter().any(|c| c[0] > 0.9));
    }

    #[test]
    fn projection_keeps_the_footprint_and_supplies_tangent_space() {
        use edge_shared::duel::basin;
        for part in basin::PARTS {
            let mesh = structure(part.bounds, part.surface, &[]);
            for attribute in [
                Mesh::ATTRIBUTE_NORMAL,
                Mesh::ATTRIBUTE_UV_0,
                Mesh::ATTRIBUTE_TANGENT,
            ] {
                assert_eq!(
                    mesh.attribute(attribute).unwrap().len(),
                    mesh.count_vertices()
                );
            }
            let Some(VertexAttributeValues::Float32x3(vertices)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!()
            };
            let mut low = Vec3::splat(f32::INFINITY);
            let mut high = Vec3::splat(f32::NEG_INFINITY);
            for &point in vertices {
                low = low.min(Vec3::from_array(point));
                high = high.max(Vec3::from_array(point));
            }
            let mut bottom = part.bounds.min;
            if part.surface == Surface::Floor {
                bottom.y = part.bounds.max.y;
            }
            assert!(low.abs_diff_eq(bottom, 1e-5));
            assert!(high.abs_diff_eq(part.bounds.max, 1e-5));
        }
    }

    #[test]
    fn adjacent_faces_of_a_prop_do_not_share_uv_across_a_corner() {
        let mut mesh = Mesh::from(Cuboid::default());
        project_prop(&mut mesh, 1.);
        let Some(VertexAttributeValues::Float32x4(tangents)) =
            mesh.attribute(Mesh::ATTRIBUTE_TANGENT)
        else {
            panic!()
        };
        assert_eq!(tangents.len(), 36);
        assert!(
            tangents
                .iter()
                .all(|t| t.iter().all(|v| v.is_finite()) && t[3].abs() == 1.)
        );
    }
}
