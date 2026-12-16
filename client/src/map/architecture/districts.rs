//! 港の外側の三地区。試合の地形と同じ箱から、地区ごとの建築と植栽を組み立てる。
mod common;
mod grove;
mod market;
mod plant;

use super::{
    Aabb, Batch, HarborMaterials, INK, LAMP, Layout, Mark, PEARL, Paint, Plan, SLATE, Side,
    Surface, Works,
};
use crate::{
    map::{quay, texture},
    round::Round,
};
use bevy::{asset::RenderAssetUsages, light::NotShadowCaster, prelude::*};
use edge_shared::duel::{Arena, basin::Part};
use std::collections::HashSet;

const RED: Paint = [221, 68, 40];
const SEA: Paint = [28, 152, 155];
const GOLD: Paint = [255, 190, 40];
const LIME: Paint = [176, 213, 84];
const WHITE: Paint = [249, 248, 228];

type Finish = Handle<StandardMaterial>;

#[derive(Resource)]
pub(in crate::map) struct Finishes {
    steel: Finish,
    glass: Finish,
    light: Finish,
    clear: Finish,
    wall: Finish,
    cloth: Finish,
    leaves: Finish,
}

impl Finishes {
    pub(super) fn new(
        materials: &mut Assets<StandardMaterial>,
        paint: &HarborMaterials,
        assets: &AssetServer,
        [steel, glass, light, clear]: [&Finish; 4],
    ) -> Self {
        // 色彩は頂点に持たせ、各地区で使う材質やテクスチャは増やさない。
        let mut tint = |source: &Finish, both: bool| {
            let mut mat = materials.get(source).unwrap().clone();
            mat.base_color = Color::WHITE;
            if both {
                mat.cull_mode = None;
                mat.double_sided = true;
            }
            materials.add(mat)
        };
        let wall = tint(&paint.surfaces[&Surface::Seawall], false);
        let cloth = tint(&paint.props["burlap"].0, true);
        let leaves = materials.add(StandardMaterial {
            base_color_texture: Some(assets.load("textures/harbor/leaf_color.ktx2")),
            diffuse_transmission: 0.30,
            cull_mode: None,
            double_sided: true,
            perceptual_roughness: 0.83,
            ..default()
        });
        Self {
            steel: steel.clone(),
            glass: glass.clone(),
            light: light.clone(),
            clear: clear.clone(),
            wall,
            cloth,
            leaves,
        }
    }
}

#[derive(Default)]
struct District {
    low: bool,
    frame: Works,
    masonry: Batch,
    fabric: Batch,
    greenhouses: Vec<Batch>,
    foliage: Vec<Batch>,
}

impl District {
    fn block(&mut self, arena: Arena, part: &Part) {
        let bounds = part.bounds;
        let p = Plan::new(bounds, 0.22);
        let accent = match arena {
            Arena::Market => RED,
            Arena::Grove => SEA,
            Arena::Plant => GOLD,
            Arena::Basin => unreachable!(),
        };
        match part.surface {
            Surface::Floor => self.boardwalk(arena, bounds, accent),
            Surface::Seawall => {
                if quay::has_windows(bounds) {
                    self.frame.windows(bounds);
                }
                self.bulwark(p, accent);
            }
            Surface::Pillar => self.frame.pillar(Plan::new(bounds, 0.07), accent),
            Surface::Awning => self.frame.canopy(Plan::new(bounds, 0.48), accent),
            Surface::Heart if arena == Arena::Market => self.clock(p),
            Surface::Heart | Surface::Bed if arena == Arena::Grove => self.flowerbed(p),
            Surface::Trunk => self.tree(p),
            Surface::Bed if arena == Arena::Market => self.counter(p),
            Surface::Bed => self.cabinet(p),
            Surface::Kiosk | Surface::Shop => {
                let small = part.surface == Surface::Kiosk;
                match arena {
                    Arena::Market => self.market(p, small),
                    Arena::Grove => {
                        // 骨組みは一棟ずつ分け、カメラや影の描画範囲から外れた棟を個別に除外できるようにする。
                        let common = std::mem::take(&mut self.frame.steel);
                        self.nursery(p, small);
                        self.greenhouses
                            .push(std::mem::replace(&mut self.frame.steel, common));
                    }
                    Arena::Plant => self.factory(p, small),
                    Arena::Basin => unreachable!(),
                }
            }
            Surface::Turbine => self.turbine(p),
            Surface::Bridge if arena == Arena::Plant && p.origin.z == 0. => self.bridge(p),
            Surface::Bridge => {
                let deck = match arena {
                    Arena::Market => [162, 98, 58],
                    Arena::Grove => [122, 168, 159],
                    _ => SLATE,
                };
                self.frame.gallery(Plan::new(bounds, 0.07), accent, deck);
            }
            Surface::Step => self
                .frame
                .step(p, if arena == Arena::Grove { LIME } else { GOLD }),
            Surface::Partition => self.frame.partition(Plan::new(bounds, 0.055), accent),
            _ => unreachable!("未定義の地区部材 {:?}", part.surface),
        }
    }

    fn build(arena: Arena, low: bool) -> Self {
        let mut district = Self { low, ..default() };
        let site = arena.site();
        for part in site.parts {
            district.block(arena, part);
        }
        for start in site.spawns {
            let sign = start.position.z.signum();
            district
                .frame
                .arrows(start.position - Vec3::Z * sign * 2.8, sign);
        }
        let size = site.floor().max;
        district.skyline(arena, size, low);
        match arena {
            Arena::Market => district.festoons(),
            Arena::Grove => district.dome(),
            Arena::Plant => district.pipes(),
            Arena::Basin => unreachable!(),
        }
        district
    }
}

/// 初回入場時だけ作成し、再戦や地区の切り替えでは既存のメッシュを表示する。
pub(in crate::map) fn prepare_district(
    mut commands: Commands,
    round: Option<Res<Round>>,
    mut prepared: Local<HashSet<Arena>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    (paint, finishes): (Res<HarborMaterials>, Res<Finishes>),
    settings: Res<crate::settings::Settings>,
) {
    let layout = Layout::active(round.as_deref());
    let Layout::Duel(arena) = layout else { return };
    if arena == Arena::Basin || !prepared.insert(arena) {
        return;
    }
    let low = settings.graphics.preset == crate::settings::QualityPreset::Low;
    let district = District::build(arena, low);
    let floor_tint = match arena {
        Arena::Market => Color::srgb_u8(255, 226, 192),
        Arena::Grove => Color::srgb_u8(223, 247, 220),
        _ => Color::srgb_u8(173, 202, 218),
    };
    let mut pavement = materials
        .get(&paint.surfaces[&Surface::Floor])
        .unwrap()
        .clone();
    pavement.base_color = floor_tint;
    let pavement = materials.add(pavement);
    let mut spawn = |mut mesh: Mesh, material: &Finish, shadow: bool| {
        if mesh.count_vertices() == 0 {
            return;
        }
        mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let mut piece = commands.spawn((
            layout,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
        ));
        if !shadow {
            piece.insert(NotShadowCaster);
        }
    };
    let site = arena.site();
    spawn(
        texture::structure(site.floor(), Surface::Floor),
        &pavement,
        false,
    );
    let mut walls = site
        .parts
        .iter()
        .filter(|p| p.surface == Surface::Seawall)
        .map(|p| texture::structure(p.bounds, p.surface));
    let mut rim = walls.next().unwrap();
    for panel in walls {
        rim.merge(&panel).expect("外壁の頂点形式は共通");
    }
    spawn(rim, &paint.surfaces[&Surface::Seawall], true);
    let Works {
        steel,
        glazing,
        panes,
        lights,
        marks,
    } = district.frame;
    for (batch, mat, casts) in [
        (steel, &finishes.steel, true),
        (glazing, &finishes.glass, true),
        (panes, &finishes.clear, false),
        (lights, &finishes.light, false),
        (district.masonry, &finishes.wall, true),
        (district.fabric, &finishes.cloth, true),
    ] {
        spawn(batch.mesh(), mat, casts);
    }
    for frame in district.greenhouses {
        spawn(frame.mesh(), &finishes.steel, true);
    }
    for plants in district.foliage {
        spawn(plants.mesh(), &finishes.leaves, true);
    }
    spawn(marks.mesh(), &paint.marks, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grove_can_cull_whole_buildings_and_beds_from_the_start() {
        use bevy::camera::{CameraProjection, primitives::Aabb as CameraBounds};

        let site = Arena::Grove.site();
        let graphics = crate::settings::Settings::default().graphics;
        let eye = site.spawns[0].position
            + Vec3::Y * edge_shared::movement::MoveTuning::DEFAULT.standing_eye_height;
        let frustum = PerspectiveProjection {
            fov: graphics.fov_degrees.to_radians(),
            aspect_ratio: graphics.window_width as f32 / graphics.window_height as f32,
            ..default()
        }
        .compute_frustum(&GlobalTransform::from_translation(eye));
        for low in [true, false] {
            let d = District::build(Arena::Grove, low);
            for (pieces, types) in [
                (d.greenhouses, &[Surface::Kiosk, Surface::Shop][..]),
                (
                    d.foliage,
                    &[Surface::Bed, Surface::Heart, Surface::Trunk][..],
                ),
            ] {
                let expected = site
                    .parts
                    .iter()
                    .filter(|p| types.contains(&p.surface))
                    .count();
                assert_eq!(pieces.len(), expected);
                let visible = pieces
                    .iter()
                    .filter(|batch| {
                        let points = batch.positions.iter().copied().map(Vec3::from_array);
                        frustum.intersects_obb_identity(&CameraBounds::enclosing(points).unwrap())
                    })
                    .count();
                assert!(visible > 0 && visible < expected);
            }
        }
    }

    #[test]
    fn district_meshes_are_finite_and_bounded() {
        for arena in [Arena::Market, Arena::Grove, Arena::Plant] {
            for low in [true, false] {
                let d = District::build(arena, low);
                let mut faces = d.frame.marks.mesh().count_vertices() / 3;
                for (name, batch) in [
                    ("steel", d.frame.steel),
                    ("windows", d.frame.glazing),
                    ("glass", d.frame.panes),
                    ("lamps", d.frame.lights),
                    ("wall", d.masonry),
                    ("cloth", d.fabric),
                ]
                .into_iter()
                .chain(d.greenhouses.into_iter().map(|g| ("greenhouse", g)))
                .chain(d.foliage.into_iter().map(|g| ("plants", g)))
                {
                    for (i, &p) in batch.positions.iter().enumerate() {
                        let n = Vec3::from_array(batch.normals[i]);
                        let u = Vec4::from_array(batch.tangents[i]).truncate();
                        assert!(
                            Vec3::from_array(p).is_finite()
                                && n.is_normalized()
                                && u.is_normalized()
                                && n.dot(u).abs() < 0.0001,
                            "{arena:?} {name} {p:?} {n} {u}"
                        );
                    }
                    for tri in batch.indices.as_chunks::<3>().0 {
                        let [a, b, c] = tri.map(|i| Vec3::from_array(batch.positions[i as usize]));
                        assert!(
                            (b - a).cross(c - a).length() > 1e-8,
                            "{arena:?} {name} {a} {b} {c}"
                        );
                        faces += 1;
                    }
                }
                let budget = if low { 80_000 } else { 115_000 };
                assert!(faces <= budget, "{arena:?} low={low} {faces}");
            }
        }
    }
}
