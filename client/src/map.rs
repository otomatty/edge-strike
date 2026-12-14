//! 試し撃ち用マップの配置と、当たり判定・描画への反映を扱う。

use std::f32::consts::FRAC_PI_2;

use bevy::{
    asset::RenderAssetUsages, camera::visibility::VisibilitySystems, light::NotShadowCaster,
    mesh::PrimitiveTopology, prelude::*,
};
use edge_shared::{
    duel::basin,
    movement::{Aabb, CollisionWorld},
};

use crate::{ClientSet, player::PlayerCamera, settings::Settings};

#[derive(Resource, Debug, Clone, Copy)]
pub struct SpawnPoint {
    pub position: Vec3,
    pub yaw: f32,
}

#[derive(Resource, Debug)]
pub struct MapCollision(pub CollisionWorld);

#[derive(Resource, Debug)]
pub struct MapDef {
    pub name: &'static str,
    pub spawn: SpawnPoint,
    pub solids: Vec<SolidDef>,
    pub props: Vec<PropDef>,
    pub targets: Vec<TargetDef>,
}

#[derive(Debug)]
pub struct SolidDef {
    pub aabb: Aabb,
    pub look: SolidLook,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolidLook {
    Floor,
    Wall,
    Block,
    Beam,
}

pub use edge_shared::duel::basin::{PropDef, PropKind};

fn glb_path(kind: PropKind) -> &'static str {
    match kind {
        PropKind::CrateWood => "props/crate_wood_lod0.glb",
        PropKind::BarrierConcrete => "props/barrier_concrete_lod0.glb",
        PropKind::DrumMetal => "props/drum_metal_lod0.glb",
        PropKind::SandbagWall => "props/sandbag_wall_lod0.glb",
        PropKind::WallConcrete => "props/wall_concrete_lod0.glb",
        PropKind::ContainerSteel => "props/container_steel_lod0.glb",
    }
}

#[derive(Debug)]
pub struct TargetDef {
    /// 的の箱の中心（m）。
    pub position: Vec3,
    pub size: Vec3,
}

impl MapDef {
    pub fn practice() -> Self {
        use PropKind::*;
        use SolidLook::{Beam, Block, Floor, Wall};

        Self {
            name: "Practice Yard",
            spawn: SpawnPoint {
                position: Vec3::new(0.0, 0.0, 4.0),
                yaw: 0.0,
            },
            solids: vec![
                solid(Floor, [-20.0, -0.2, -36.0], [20.0, 0.0, 20.0]),
                solid(Wall, [-20.0, 0.0, -36.0], [-19.6, 4.0, 20.0]),
                solid(Wall, [19.6, 0.0, -36.0], [20.0, 4.0, 20.0]),
                solid(Wall, [-19.6, 0.0, -36.0], [19.6, 4.0, -35.6]),
                solid(Wall, [-19.6, 0.0, 19.6], [19.6, 4.0, 20.0]),
                // 高さ 1 m の箱を床に 0.2 m 埋め、既定のジャンプで乗れるようにする。
                solid(Block, [-5.0, -0.2, -5.0], [-2.0, 0.8, -2.0]),
                solid(Beam, [2.0, 1.5, -6.0], [6.0, 1.85, -4.0]),
            ],
            props: [
                // ブロック (0.8 m) → 床の木箱 (1.0 m) → ブロック上の木箱 (1.8 m)
                // → コンテナ (2.59 m)。床の木箱へはブロックの奥から渡る。
                (CrateWood, [-3.15, 0.0, -5.6], 0),
                (CrateWood, [-4.45, 0.8, -4.5], 1),
                (ContainerSteel, [-8.15, 0.0, -5.5], 0),
                // 的の手前の低い遮蔽物。右手前の的は下側が隠れる。
                (BarrierConcrete, [8.4, 0.0, -2.6], 0),
                (SandbagWall, [3.3, 0.0, -15.0], 0),
                (SandbagWall, [-6.5, 0.0, -13.0], 0),
                // 射撃レーンの左右に間隔を空けて遮蔽物を並べる。
                (DrumMetal, [-9.7, 0.0, 1.2], 0),
                (WallConcrete, [-13.6, 0.0, -8.4], 1),
                (BarrierConcrete, [-10.0, 0.0, -16.7], 1),
                (WallConcrete, [-12.0, 0.0, -23.8], 0),
                (DrumMetal, [-9.5, 0.0, -27.0], 0),
                (DrumMetal, [10.6, 0.0, -1.8], 0),
                (WallConcrete, [11.8, 0.0, -8.8], 1),
                (BarrierConcrete, [8.2, 0.0, -13.9], 1),
                (DrumMetal, [11.2, 0.0, -19.4], 0),
                (WallConcrete, [8.4, 0.0, -25.0], 0),
            ]
            .map(|(kind, position, quarter_turns)| PropDef {
                kind,
                position: Vec3::from_array(position),
                quarter_turns,
            })
            .into(),
            targets: [
                [0.0, 1.6, -4.0],
                [9.0, 0.8, -3.0],
                [-6.0, 2.15, -10.0],
                // 初期位置から見ると、的の上半分が梁に隠れる。
                [6.4, 1.4, -11.0],
                [4.2, 1.0, -21.0],
                [-5.0, 2.65, -31.0],
            ]
            .map(|position| TargetDef {
                position: Vec3::from_array(position),
                size: Vec3::new(0.6, 1.0, 0.15),
            })
            .into(),
        }
    }

    pub fn collision(&self) -> MapCollision {
        let mut floor_y = 0.0;
        let mut boxes = Vec::new();
        for solid in &self.solids {
            if solid.look == SolidLook::Floor {
                floor_y = solid.aabb.max.y;
            } else {
                boxes.push(solid.aabb);
            }
        }
        boxes.extend(self.props.iter().map(PropDef::aabb));
        MapCollision(CollisionWorld { floor_y, boxes })
    }
}

fn solid(look: SolidLook, min: [f32; 3], max: [f32; 3]) -> SolidDef {
    SolidDef {
        aabb: Aabb::from_min_max(Vec3::from_array(min), Vec3::from_array(max)),
        look,
    }
}

/// 練習の当たり判定と同時に保持し、モードを変えても元の配置を汚さない。
#[derive(Resource)]
pub struct DuelCollision(pub CollisionWorld);

pub struct MapPlugin;

impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        let map = MapDef::practice();
        app.insert_resource(map.collision())
            .insert_resource(DuelCollision(basin::collision()))
            .insert_resource(map.spawn)
            .insert_resource(map);
    }
}

pub struct MapRenderPlugin;

impl Plugin for MapRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, harbor);
        app.add_systems(
            Startup,
            (
                spawn_map_meshes,
                spawn_basin,
                spawn_props,
                spawn_collision_lines,
            ),
        )
        .add_systems(
            PostUpdate,
            (cull_props, show_layout)
                .after(ClientSet::Present)
                .before(VisibilitySystems::VisibilityPropagate),
        );
    }
}

pub(crate) fn spawn_map_meshes(
    mut commands: Commands,
    map: Res<MapDef>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for solid in &map.solids {
        let size = solid.aabb.max - solid.aabb.min;
        let center = solid.aabb.min + size * 0.5;
        let color = match solid.look {
            SolidLook::Floor => Color::srgb(0.29, 0.34, 0.39),
            SolidLook::Wall => Color::srgb(0.49, 0.54, 0.58),
            SolidLook::Block => Color::srgb(0.34, 0.62, 0.55),
            SolidLook::Beam => Color::srgb(0.79, 0.48, 0.22),
        };
        commands.spawn((
            Layout::Practice,
            Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
            MeshMaterial3d(materials.add(color)),
            Transform::from_translation(center),
        ));
        if solid.look == SolidLook::Floor {
            commands.spawn((
                Layout::Practice,
                Mesh3d(meshes.add(floor_markings(solid.aabb))),
                MeshMaterial3d(materials.add(Color::srgb(0.42, 0.49, 0.54))),
                NotShadowCaster,
            ));
        }
    }

    commands.insert_resource(GlobalAmbientLight {
        brightness: 245.0,
        ..default()
    });
    commands.spawn((
        DirectionalLight {
            illuminance: 6500.0,
            ..default()
        },
        Transform::IDENTITY.looking_to(Vec3::new(-0.5, -1.0, -0.4), Vec3::Y),
    ));
}

fn floor_markings(floor: Aabb) -> Mesh {
    const SPACING: usize = 4;
    const HALF_WIDTH: f32 = 0.025;

    // 射撃レーンを横切る帯を一つのメッシュにまとめる。
    let y = floor.max.y + 0.002;
    let mut positions = Vec::new();
    for z in (floor.min.z as i32 + SPACING as i32..floor.max.z as i32).step_by(SPACING) {
        let near = z as f32 + HALF_WIDTH;
        let far = z as f32 - HALF_WIDTH;
        let a = [floor.min.x, y, far];
        let b = [floor.min.x, y, near];
        let c = [floor.max.x, y, near];
        let d = [floor.max.x, y, far];
        positions.extend([a, b, c, a, c, d]);
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Layout {
    Practice,
    Basin,
}

impl Layout {
    fn active(round: Option<&crate::round::Round>) -> Self {
        if round.is_some_and(|round| round.duel().is_some()) {
            Self::Basin
        } else {
            Self::Practice
        }
    }
}

fn show_layout(
    round: Option<Res<crate::round::Round>>,
    mut last: Local<Option<Layout>>,
    mut pieces: Query<(&Layout, &mut Visibility)>,
) {
    let layout = Layout::active(round.as_deref());
    if *last == Some(layout) {
        return;
    }
    *last = Some(layout);
    for (piece, mut visibility) in &mut pieces {
        visibility.set_if_neq(if *piece == layout {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

fn spawn_basin(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    use basin::Surface::*;
    let cube = meshes.add(Cuboid::default());
    let mut paint = std::collections::HashMap::new();
    for part in basin::PARTS {
        let material = paint.entry(part.surface).or_insert_with(|| {
            let color = match part.surface {
                Floor => Color::srgb(0.19, 0.30, 0.36),
                Seawall => Color::srgb(0.53, 0.62, 0.67),
                Deck => Color::srgb(0.26, 0.55, 0.55),
                Frame => Color::srgb(0.10, 0.22, 0.30),
                Crane => Color::srgb(1.00, 0.63, 0.08),
                Blue => Color::srgb(0.08, 0.45, 0.85),
                Orange => Color::srgb(0.94, 0.28, 0.10),
                Stripe => Color::srgb(0.96, 0.78, 0.25),
                Light => Color::srgb(0.57, 1., 0.97),
            };
            materials.add(StandardMaterial {
                base_color: color,
                emissive: if part.surface == Light {
                    LinearRgba::rgb(0.42, 1.26, 1.27)
                } else {
                    LinearRgba::BLACK
                },
                ..default()
            })
        });
        let Aabb { min, max } = part.bounds;
        commands.spawn((
            Layout::Basin,
            Mesh3d(cube.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation((max + min) * 0.5).with_scale(max - min),
        ));
    }
}

#[derive(Component)]
struct PropScene {
    level: u8,
    layout: Layout,
}

fn spawn_props(mut commands: Commands, map: Res<MapDef>, assets: Res<AssetServer>) {
    for (layout, props) in [
        (Layout::Practice, map.props.as_slice()),
        (Layout::Basin, basin::PROPS),
    ] {
        for prop in props {
            let rotation = Quat::from_rotation_y(f32::from(prop.quarter_turns % 4) * FRAC_PI_2);
            for level in 0..=2 {
                let path = glb_path(prop.kind).replace("lod0", &format!("lod{level}"));
                commands.spawn((
                    PropScene { level, layout },
                    WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path))),
                    Transform::from_translation(prop.position).with_rotation(rotation),
                    Visibility::Hidden,
                ));
            }
        }
    }
}

fn cull_props(
    round: Option<Res<crate::round::Round>>,
    settings: Res<Settings>,
    camera: Single<&Transform, With<PlayerCamera>>,
    mut props: Query<(&PropScene, &Transform, &mut Visibility)>,
) {
    // 画面分割では近い方のカメラに合わせ、2人目の周辺も表示する。
    let other = round
        .as_ref()
        .and_then(|round| round.duel())
        .filter(|session| session.opponent == crate::duel::Opponent::Local)
        .map(|session| session.game.fighters()[1].eye());
    let layout = Layout::active(round.as_deref());
    for (scene, prop, mut visibility) in &mut props {
        if scene.layout != layout {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        let mut d = camera.translation.distance(prop.translation);
        if let Some(eye) = other {
            d = d.min(eye.distance(prop.translation));
        }
        let selected = u8::from(d >= 12.) + u8::from(d >= 24.);
        visibility.set_if_neq(
            if d <= settings.graphics.view_distance && selected == scene.level {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        );
    }
}

fn spawn_collision_lines(
    mut commands: Commands,
    settings: Res<Settings>,
    map: Res<MapDef>,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
) {
    if !settings.debug.show_collision {
        return;
    }
    for (layout, props) in [
        (Layout::Practice, map.props.as_slice()),
        (Layout::Basin, basin::PROPS),
    ] {
        let mut lines = GizmoAsset::new();
        for prop in props {
            let Aabb { min, max } = prop.aabb();
            let size = max - min;
            lines.cube(
                Transform::from_translation(min + size * 0.5).with_scale(size),
                Color::srgb(0.1, 1.0, 0.8),
            );
        }
        commands.spawn((
            layout,
            Visibility::default(),
            Gizmo {
                handle: gizmos.add(lines),
                depth_bias: -0.001,
                ..default()
            },
        ));
    }
}

#[derive(Component)]
pub(crate) struct ViewModel;

/// 外壁より外側の港のシルエット。プレイ領域の衝突には影響しない。
pub(crate) fn harbor(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera: Single<Entity, With<PlayerCamera>>,
    assets: Res<AssetServer>,
) {
    let sky = Color::srgb(0.65, 0.82, 0.86);
    commands.insert_resource(ClearColor(sky));
    commands
        .entity(*camera)
        .insert(DistanceFog {
            color: sky,
            falloff: FogFalloff::Linear {
                start: 18.,
                end: 72.,
            },
            ..default()
        })
        .with_child((
            ViewModel,
            WorldAssetRoot(
                assets.load(GltfAssetLabel::Scene(0).from_asset("weapons/ar_kite_lod0.glb")),
            ),
            Transform::from_xyz(0.19, -0.205, -0.22).with_rotation(Quat::from_rotation_y(0.14)),
        ));

    let cube = meshes.add(Cuboid::default());
    let steel = materials.add(Color::srgb(0.13, 0.24, 0.30));
    let ochre = materials.add(Color::srgb(0.97, 0.52, 0.13));
    let glass = materials.add(Color::srgb(0.34, 0.56, 0.65));
    let mut block = |pos: [f32; 3], size: [f32; 3], color: &Handle<StandardMaterial>, tilt: f32| {
        commands.spawn((
            Mesh3d(cube.clone()),
            MeshMaterial3d(color.clone()),
            Transform::from_translation(Vec3::from_array(pos))
                .with_scale(Vec3::from_array(size))
                .with_rotation(Quat::from_rotation_z(tilt)),
            NotShadowCaster,
        ));
    };
    for i in -5i32..=5 {
        let x = i as f32 * 8.;
        let height = 6. + (i * 7).rem_euclid(11) as f32;
        block([x, height / 2., -46.], [7.6, height, 6.], &steel, 0.);
        block([x, height - 1.5, -42.9], [7.5, 1.1, 0.15], &glass, 0.);
        block([x - 2., height + 1., -46.], [1.5, 2., 2.], &glass, 0.);
    }
    for (x, z, h, sign) in [
        (-24., -24., 17., 1.),
        (23., -16., 13., -1.),
        (-11., -39., 20., 1.),
    ] {
        for dx in [-1.5, 1.5] {
            block([x + dx, h / 2., z], [0.7, h, 1.], &steel, 0.);
        }
        block([x, h, z], [5., 2., 3.], &ochre, 0.);
        block([x + sign * 5., h + 1.5, z], [22., 0.75, 1.], &ochre, 0.);
        block([x, h + 3., z], [0.45, 6., 0.45], &steel, 0.);
        block(
            [x + sign * 6., h + 3.7, z],
            [13., 0.18, 0.2],
            &steel,
            -sign * 0.33,
        );
        let tip = x + sign * 13.;
        block([tip, h - 1., z], [0.1, 5., 0.1], &steel, 0.);
        block([tip, h - 4.5, z], [4., 2., 2.], &glass, 0.);
    }
    for i in -5..=5 {
        let z = i as f32 * 5. - 8.;
        for x in [-19.56, 19.56] {
            block([x, 2., z], [0.07, 4., 0.4], &steel, 0.);
            block([x, 4., z], [0.12, 0.25, 5.], &ochre, 0.);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::hit::{HitKind, HitQuery, TargetVolume, hitscan};
    use edge_shared::movement::{MoveTuning, PlayerState, player_aabb};

    #[test]
    fn prop_glb_files_exist() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        for kind in [
            PropKind::CrateWood,
            PropKind::BarrierConcrete,
            PropKind::DrumMetal,
            PropKind::SandbagWall,
            PropKind::WallConcrete,
            PropKind::ContainerSteel,
        ] {
            let path = assets.join(glb_path(kind));
            assert!(
                path.is_file(),
                "小物の GLB が見つかりません: {}",
                path.display()
            );
        }
    }

    #[test]
    fn prop_bounds_rotate_around_the_bottom_center() {
        let position = Vec3::new(3.0, 2.0, 4.0);
        for (quarter_turns, half_x, half_z) in [
            (0, 1.0, 0.3),
            (1, 0.3, 1.0),
            (2, 1.0, 0.3),
            (3, 0.3, 1.0),
            (5, 0.3, 1.0),
        ] {
            let bounds = PropDef {
                kind: PropKind::BarrierConcrete,
                position,
                quarter_turns,
            }
            .aabb();
            assert_eq!(bounds.min, position + Vec3::new(-half_x, 0.0, -half_z));
            assert_eq!(bounds.max, position + Vec3::new(half_x, 0.8, half_z));
        }
    }

    #[test]
    fn practice_boxes_do_not_overlap() {
        let map = MapDef::practice();
        let mut boxes: Vec<_> = map.solids.iter().map(|solid| solid.aabb).collect();
        // 既存のブロックは床に埋めているため、その一組だけ許容する。
        let floor = boxes.iter().position(|bounds| bounds.max.y == 0.0).unwrap();
        let block = map
            .solids
            .iter()
            .position(|solid| solid.look == SolidLook::Block)
            .unwrap();
        let spawn = player_aabb(
            &PlayerState {
                position: map.spawn.position,
                ..default()
            },
            &MoveTuning::DEFAULT,
        );
        boxes.push(spawn);
        boxes.extend(map.props.iter().map(PropDef::aabb));
        for (i, left) in boxes.iter().enumerate() {
            for (j, right) in boxes.iter().enumerate().skip(i + 1) {
                if i == floor && j == block {
                    continue;
                }
                assert!(
                    !left.min.cmplt(right.max).all() || !right.min.cmplt(left.max).all(),
                    "boxes {i} and {j}: {left:?}, {right:?}"
                );
            }
        }
    }

    #[test]
    fn practice_cover_leaves_part_of_each_target_visible() {
        let map = MapDef::practice();
        let origin = map.spawn.position + Vec3::Y * MoveTuning::DEFAULT.standing_eye_height;
        let collision = map.collision();
        let volumes: Vec<_> = map
            .targets
            .iter()
            .zip(0..)
            .map(|(def, id)| TargetVolume {
                id,
                aabb: Aabb::from_center_half_extents(def.position, def.size * 0.5),
            })
            .collect();
        for (def, volume) in map.targets.iter().zip(&volumes) {
            let hit = |height: f32| {
                let point = def.position + Vec3::Y * height;
                hitscan(&HitQuery {
                    origin,
                    direction: (point - origin).normalize(),
                    max_distance: 200.0,
                    world: &collision.0,
                    targets: &volumes,
                })
                .unwrap()
                .kind
            };
            let upper = hit(def.size.y * 0.4);
            let lower = hit(-def.size.y * 0.4);
            assert!(
                [upper, lower].contains(&HitKind::Target(volume.id)),
                "target {}",
                volume.id
            );
            if volume.id == 1 {
                assert_eq!(upper, HitKind::Target(volume.id));
                assert_eq!(lower, HitKind::World);
            }
        }
    }
}
