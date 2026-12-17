//! 足元だけを薄く暗くする。全画面の深度や追加のテクスチャは読まない。
use super::{Aabb, HarborMaterials, Layout, MapDef, SolidLook, basin};
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// 直線部分と角を別の頂点にすると、長い壁でも四隅だけを丸くぼかせる。
#[derive(Default)]
struct Contact {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Contact {
    fn add(&mut self, bounds: Aabb, floor: f32) {
        if bounds.min.y > floor + 0.05 || bounds.max.y < floor + 0.1 {
            return;
        }
        let center = (bounds.max + bounds.min) * 0.5;
        let half = (bounds.max - bounds.min).xz() * 0.5;
        let reach = (bounds.max.y - floor).clamp(0.45, 1.4);
        // 内縁をわずかに物体の下に入れて、実際の形と外接箱の差を吸収する。
        let inset = (half.min_element() * 0.6).min(0.12);
        for (margin, alpha) in [
            (-inset, 0.82),
            (0.035, 0.48),
            (0.17 * reach, 0.17),
            (0.52 * reach, 0.),
        ] {
            let first = self.positions.len() as u32;
            let Vec2 { x, y: z } = half + margin;
            let r = (0.025 + margin.max(0.) * 0.6).min(x.min(z) * 0.65);
            let corners = [
                (-x + r, -z),
                (-x, -z + r),
                (-x, z - r),
                (-x + r, z),
                (x - r, z),
                (x, z - r),
                (x, -z + r),
                (x - r, -z),
            ];
            for (i, (dx, dz)) in corners.into_iter().enumerate() {
                self.positions
                    .push([center.x + dx, floor + 0.001, center.z + dz]);
                self.colors.push([0.009, 0.016, 0.026, alpha]);
                if margin > 0. {
                    let a = first + i as u32;
                    let b = first + (i as u32 + 1) % 8;
                    self.indices.extend([a - 8, a, b, a - 8, b, b - 8]);
                }
            }
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            vec![[0., 1., 0.]; self.positions.len()],
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// 物体を隠したときは接地影も同時に消すため、各 LOD のルートで共有する。
pub(super) fn prop(bounds: Aabb) -> Mesh {
    let mut contact = Contact::default();
    contact.add(bounds, 0.);
    contact.mesh()
}

pub(super) fn spawn(
    mut commands: Commands,
    map: Res<MapDef>,
    mut meshes: ResMut<Assets<Mesh>>,
    paint: Res<HarborMaterials>,
) {
    let mut practice = Contact::default();
    for part in &map.solids {
        if part.look != SolidLook::Floor {
            practice.add(part.aabb, 0.);
        }
    }
    let districts = basin::Arena::ALL.into_iter().map(|arena| {
        let mut shadow = Contact::default();
        for part in arena.site().parts {
            if part.solid() {
                shadow.add(part.bounds, 0.);
            }
        }
        (Layout::Duel(arena), shadow)
    });
    for (layout, contact) in std::iter::once((Layout::Practice, practice)).chain(districts) {
        commands.spawn((
            layout,
            Mesh3d(meshes.add(contact.mesh())),
            MeshMaterial3d(paint.contact.clone()),
            NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn footprint_fades_outwards_and_ignores_overhead_parts() {
        let mut patch = Contact::default();
        patch.add(Aabb::from_min_max(Vec3::Y, Vec3::ONE + Vec3::Y), 0.);
        assert!(patch.positions.is_empty());
        for &b in &basin::collision().boxes {
            patch.add(b, 0.);
        }
        assert!(!patch.indices.is_empty());
        for &[i, j, k] in patch.indices.as_chunks::<3>().0 {
            let [a, b, c] = [i, j, k].map(|n| Vec3::from_array(patch.positions[n as usize]));
            assert!((b - a).cross(c - a).y > 0.);
            assert!(a.y > 0. && a.y < 0.002);
        }
        for ring in patch.colors.as_chunks::<32>().0 {
            assert!(ring[0][3] > ring[8][3] && ring[8][3] > ring[16][3]);
            assert_eq!(ring[24][3], 0.);
        }
    }
}
