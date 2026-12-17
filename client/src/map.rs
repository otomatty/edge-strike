//! 練習場と各対戦地区の配置、当たり判定、港の描画を扱う。
mod architecture;
mod contact;
mod marks;
mod material;
mod quay;
mod scenery;
mod texture;

use basin::{Arena, Surface};
pub(crate) use material::HarborMaterials;
pub(crate) use material::material as surface_material;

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

/// メニューの選択は再戦・タイトル復帰でも保持し、試合中の地形は開始時に確定する。
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SelectedArena(pub Arena);

impl std::str::FromStr for SelectedArena {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "basin" => Ok(Self(Arena::Basin)),
            "market" => Ok(Self(Arena::Market)),
            "grove" => Ok(Self(Arena::Grove)),
            "plant" => Ok(Self(Arena::Plant)),
            _ => Err("basin / market / grove / plant のいずれかを指定してください"),
        }
    }
}

impl SelectedArena {
    pub fn artwork(self) -> &'static str {
        match self.0 {
            Arena::Basin => "desktop/port.png",
            Arena::Market => "desktop/market.png",
            Arena::Grove => "desktop/grove.png",
            Arena::Plant => "desktop/plant.png",
        }
    }

    pub fn title(self) -> &'static str {
        match self.0 {
            Arena::Basin => "TIDAL PORT",
            Arena::Market => "FIRST BELL",
            Arena::Grove => "SALTBLOOM",
            Arena::Plant => "TIDECOIL",
        }
    }
}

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
    Module(Surface),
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
        use SolidLook::{Beam, Block, Floor, Module, Wall};
        use Surface::{Awning, Pillar, Skid, Terminal};
        let mut solids = vec![
            solid(Floor, [-28., -0.2, -44.], [28., 0., 28.]),
            solid(Wall, [-28., 0., -44.], [-27.6, 4., 28.]),
            solid(Wall, [27.6, 0., -44.], [28., 4., 28.]),
            solid(Wall, [-27.6, 0., -44.], [27.6, 4., -43.6]),
            solid(Wall, [-27.6, 0., 27.6], [27.6, 4., 28.]),
            // 高さ 1 m の箱を床に 0.2 m 埋め、既定のジャンプで乗れるようにする。
            solid(Block, [-5., -0.2, -5.], [-2., 0.8, -2.]),
            solid(Beam, [2., 1.5, -6.], [6., 1.85, -4.]),
            // 中央の練習設備を残し、周囲に管理棟と搬入ヤードを加える。
            solid(Module(Awning), [-7.4, 5.1, -1.6], [7.4, 5.78, 10.8]),
            solid(Module(Terminal), [-13., 0., -14.8], [-8.15, 5.7, -9.75]),
            solid(Module(Terminal), [6.72, 0., -10.4], [10.48, 4.5, -5.55]),
            solid(Module(Terminal), [-5.6, 0., -42.], [5.6, 7.7, -36.]),
            solid(Module(Skid), [-9.6, 0., -1.75], [-6.9, 1.17, -0.3]),
            solid(Module(Skid), [14.1, 0., -6.], [17.8, 1.38, -3.5]),
            solid(Module(Terminal), [-6.4, 0., 16.], [6.4, 5.3, 22.]),
        ];
        for side in [-1., 1.] {
            let mut bay = |surface, x: f32, z: f32, w: f32, d: f32, base, height| {
                let x = x * side;
                solids.push(solid(
                    Module(surface),
                    [x - w / 2., base, z - d / 2.],
                    [x + w / 2., base + height, z + d / 2.],
                ));
            };
            for z in [0.65, 9.6] {
                bay(Pillar, 6.2, z, 0.86, 1.12, 0., 5.1);
            }
            // 両側の回廊は荷役棟の脇を通り、手前と奥の広場に出られる。
            bay(Awning, 24., -10., 7., 30., 4.45, 0.72);
            for z in [-23.5, -16.5, -10., -3.5, 3.5] {
                for x in [21.24, 26.76] {
                    bay(Pillar, x, z, 0.76, 1., 0., 4.45);
                }
            }
            bay(Terminal, 16.8, -21., 5.7, 8., 0., 6.1);
            bay(Terminal, 18., 16.65, 7., 7., 0., 4.65);
            bay(Skid, 10.2, 12.4, 2.5, 3.6, 0., 1.2);
            bay(Skid, 16., -32., 4.6, 2.3, 0., 1.4);
        }
        Self {
            name: "Practice Yard",
            spawn: SpawnPoint {
                position: Vec3::new(0.0, 0.0, 4.0),
                yaw: 0.0,
            },
            solids,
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
                (ContainerSteel, [-16.8, 0., -4.4], 1),
                (ContainerSteel, [17.4, 0., -12.], 0),
                (ContainerSteel, [-11., 0., -35.8], 1),
                (ContainerSteel, [10.1, 0., -37.5], 0),
                (ContainerSteel, [9.8, 0., 20.5], 1),
                (CrateWood, [-8.7, 0., 22.], 0),
                (CrateWood, [-8.7, 1., 22.], 1),
                (DrumMetal, [-9.7, 0., 22.], 0),
                (BarrierConcrete, [15.6, 0., 6.5], 1),
                (SandbagWall, [-17.3, 0., 7.2], 0),
                (BarrierConcrete, [21.8, 0., -28.2], 0),
                (WallConcrete, [-22.4, 0., -31.6], 1),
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
        app.init_resource::<SelectedArena>()
            .insert_resource(map.collision())
            .insert_resource(DuelCollision(basin::collision()))
            .insert_resource(map.spawn)
            .insert_resource(map);
    }
}

pub struct MapRenderPlugin;

impl Plugin for MapRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, material::prepare)
            .add_observer(texture::finish_props)
            .add_systems(PostStartup, harbor);
        app.add_systems(
            Startup,
            (
                spawn_map_meshes,
                spawn_basin,
                spawn_props,
                architecture::spawn,
                contact::spawn,
                marks::spawn,
                quay::spawn,
                scenery::spawn,
                spawn_collision_lines,
            ),
        )
        .add_systems(
            PostUpdate,
            architecture::prepare_district.before(show_layout),
        )
        .add_systems(
            PostUpdate,
            (
                cull_props.before(bevy::transform::TransformSystems::Propagate),
                show_layout,
                material::adjust_views.before(bevy::camera::CameraUpdateSystems),
            )
                .after(ClientSet::Present)
                .before(VisibilitySystems::VisibilityPropagate),
        );
    }
}

const SUN_DIRECTION: Vec3 = Vec3::new(-0.5, -0.74, 0.45);

fn spawn_map_meshes(
    mut commands: Commands,
    map: Res<MapDef>,
    mut meshes: ResMut<Assets<Mesh>>,
    paint: Res<HarborMaterials>,
) {
    for solid in &map.solids {
        let surface = match solid.look {
            SolidLook::Floor => Surface::Floor,
            SolidLook::Wall => Surface::Seawall,
            SolidLook::Block => Surface::Deck,
            SolidLook::Beam => Surface::Crane,
            SolidLook::Module(_) => continue,
        };
        let mut mesh = texture::structure(solid.aabb, surface);
        mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let mut piece = commands.spawn((
            Layout::Practice,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(paint.surfaces[&surface].clone()),
        ));
        if solid.look == SolidLook::Floor {
            // 床は影を受ける。床より低い面は見えないのでシャドウマップへの描画は省く。
            piece.insert(NotShadowCaster);
            let mut marks = floor_markings(solid.aabb);
            texture::project(&mut marks, 1.2);
            commands.spawn((
                Layout::Practice,
                Mesh3d(meshes.add(marks)),
                MeshMaterial3d(paint.chalk.clone()),
                NotShadowCaster,
            ));
        }
    }
    commands.insert_resource(GlobalAmbientLight {
        brightness: 115.0,
        color: Color::srgb_u8(198, 218, 234),
        ..default()
    });
    commands.spawn((
        DirectionalLight {
            color: Color::srgb_u8(255, 238, 212),
            illuminance: 8100.0,
            ..default()
        },
        // ワールドと両プレイヤーの影を同じ太陽光で描く。
        bevy::camera::visibility::RenderLayers::from_layers(&[0, 1, 2]),
        Transform::IDENTITY.looking_to(SUN_DIRECTION, Vec3::Y),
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
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Layout {
    Practice,
    Duel(Arena),
    /// 既存の港の近景。新地区の床とは一部重なるため切り替える。
    InnerPort,
}

impl Layout {
    fn active(round: Option<&crate::round::Round>) -> Self {
        round
            .and_then(|round| round.duel())
            .map_or(Self::Practice, |duel| Self::Duel(duel.arena))
    }

    /// 対戦では相手と進路を遮る物を同じ距離まで残す。遠景の荷物は簡易モデルで描く。
    fn view_distance(self, requested: f32) -> f32 {
        if let Self::Duel(arena) = self {
            let floor = arena.site().floor();
            requested.max(floor.max.distance(floor.min))
        } else {
            requested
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
        let backdrop = *piece == Layout::InnerPort
            && matches!(layout, Layout::Practice | Layout::Duel(Arena::Basin));
        visibility.set_if_neq(if *piece == layout || backdrop {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

fn spawn_basin(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    paint: Res<HarborMaterials>,
) {
    // 実寸で UV を割り当てた後、同じ材質の静止部材をまとめる。
    let mut groups = std::collections::HashMap::<Surface, Mesh>::new();
    for part in basin::PARTS {
        if architecture::is_module(part.surface) {
            continue;
        }
        let mesh = texture::structure(part.bounds, part.surface);
        if let Some(group) = groups.get_mut(&part.surface) {
            group.merge(&mesh).expect("同じ面の頂点形式は共通");
        } else {
            groups.insert(part.surface, mesh);
        }
    }
    for (surface, mut mesh) in groups {
        mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let mut piece = commands.spawn((
            Layout::Duel(Arena::Basin),
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(paint.surfaces[&surface].clone()),
        ));
        if matches!(surface, Surface::Stripe | Surface::Floor) {
            piece.insert(NotShadowCaster);
        }
    }
}

#[derive(Component)]
struct PropScene {
    level: u8,
    locations: Vec<(Layout, Transform)>,
    active: bool,
}

fn prop_layouts(map: &MapDef) -> impl Iterator<Item = (Layout, &[PropDef])> {
    std::iter::once((Layout::Practice, map.props.as_slice())).chain(
        Arena::ALL
            .into_iter()
            .map(|a| (Layout::Duel(a), a.site().props)),
    )
}

// 地区は同時に表示されない。足元の影、コンテナの番号が同じ物を地区間で使い回す。
struct PropSlot {
    kind: PropKind,
    ground: bool,
    other: bool,
    locations: Vec<(Layout, Transform)>,
}

fn prop_slots(map: &MapDef) -> Vec<PropSlot> {
    let mut slots: Vec<PropSlot> = Vec::new();
    for (layout, props) in prop_layouts(map) {
        for prop in props {
            let kind = prop.kind;
            let ground = prop.position.y == 0.;
            let other = kind == PropKind::ContainerSteel && prop.position.x > 0.;
            let rotation = Quat::from_rotation_y(f32::from(prop.quarter_turns % 4) * FRAC_PI_2);
            let transform = Transform::from_translation(prop.position).with_rotation(rotation);
            if let Some(slot) = slots.iter_mut().find(|slot| {
                slot.kind == kind
                    && slot.ground == ground
                    && slot.other == other
                    && slot.locations.iter().all(|(used, _)| *used != layout)
            }) {
                slot.locations.push((layout, transform));
            } else {
                slots.push(PropSlot {
                    kind,
                    ground,
                    other,
                    locations: vec![(layout, transform)],
                });
            }
        }
    }
    slots
}

fn spawn_props(
    mut commands: Commands,
    map: Res<MapDef>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    paint: Res<HarborMaterials>,
) {
    let mut labels = std::collections::HashMap::new();
    let mut footprints = std::collections::HashMap::new();
    for prop in prop_slots(&map) {
        let patch = prop.ground.then(|| {
            footprints
                .entry(std::mem::discriminant(&prop.kind))
                .or_insert_with(|| meshes.add(contact::prop(prop.kind.local_bounds())))
                .clone()
        });
        for level in 0..=2 {
            let path = glb_path(prop.kind).replace("lod0", &format!("lod{level}"));
            let mut scene = commands.spawn((
                PropScene {
                    level,
                    locations: prop.locations.clone(),
                    active: false,
                },
                WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path))),
                Transform::IDENTITY,
                Visibility::Hidden,
            ));
            if let Some(mesh) = &patch {
                scene.insert((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(paint.contact.clone()),
                    NotShadowCaster,
                ));
            }
            if prop.kind == PropKind::ContainerSteel {
                // 表示距離で本体を隠したとき、文字や警戒帯だけを残さない。
                scene.with_child((
                    Mesh3d(
                        labels
                            .entry((level, prop.other))
                            .or_insert_with_key(|&(l, side)| {
                                meshes.add(marks::Sheet::freight(l, side))
                            })
                            .clone(),
                    ),
                    MeshMaterial3d(paint.marks.clone()),
                    NotShadowCaster,
                ));
            }
        }
    }
}

fn cull_props(
    round: Option<Res<crate::round::Round>>,
    settings: Res<Settings>,
    camera: Single<&Transform, With<PlayerCamera>>,
    mut last: Local<Option<Layout>>,
    mut props: Query<(&mut PropScene, &mut Transform, &mut Visibility), Without<PlayerCamera>>,
) {
    // 画面分割では近い方のカメラに合わせ、2人目の周辺も表示する。
    let other = round
        .as_ref()
        .and_then(|round| round.duel())
        .filter(|session| session.opponent == crate::duel::Opponent::Local)
        .map(|session| session.game.fighters()[1].eye());
    let layout = Layout::active(round.as_deref());
    let changed = last.replace(layout) != Some(layout);
    let max_d = layout
        .view_distance(settings.graphics.view_distance)
        .powi(2);
    for (mut scene, mut prop, mut visibility) in &mut props {
        if changed {
            let at = scene
                .locations
                .iter()
                .find(|(id, _)| *id == layout)
                .map(|(_, p)| *p);
            scene.active = at.is_some();
            if let Some(transform) = at {
                prop.set_if_neq(transform);
            } else {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
        if !scene.active {
            continue;
        }
        let mut d = camera.translation.distance_squared(prop.translation);
        if let Some(eye) = other {
            d = d.min(eye.distance_squared(prop.translation));
        }
        let selected = u8::from(d >= 12. * 12.) + u8::from(d >= 24. * 24.);
        visibility.set_if_neq(if d <= max_d && selected == scene.level {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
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
    for (layout, props) in prop_layouts(&map) {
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

impl ViewModel {
    pub(crate) fn placement() -> Transform {
        Transform::from_xyz(0.19, -0.205, -0.22).with_rotation(Quat::from_rotation_y(0.14))
    }
}

/// 主画面の空と霧。分割画面のカメラはこの後に設定する。
pub(crate) fn harbor(
    mut commands: Commands,
    paint: Res<HarborMaterials>,
    camera: Single<Entity, With<PlayerCamera>>,
    assets: Res<AssetServer>,
) {
    commands.insert_resource(ClearColor(HarborMaterials::HAZE));
    commands
        .entity(*camera)
        .insert(paint.atmosphere())
        .with_child((
            ViewModel,
            crate::weapon::armory::Equipped::local(),
            WorldAssetRoot(
                assets.load(GltfAssetLabel::Scene(0).from_asset("weapons/ar_kite_lod0.glb")),
            ),
            ViewModel::placement(),
        ));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::hit::{HitKind, HitQuery, TargetVolume, hitscan};
    use edge_shared::movement::{MoveTuning, PlayerState, player_aabb};

    #[test]
    fn duel_keeps_distant_players_and_obstacles_in_view_even_on_low() {
        for arena in Arena::ALL {
            let layout = Layout::Duel(arena);
            let floor = arena.site().floor();
            let diagonal = floor.max.xz().distance(floor.min.xz());
            assert!(layout.view_distance(60.) >= diagonal, "{arena:?}");
            assert_eq!(layout.view_distance(250.), 250.);
        }
        assert_eq!(Layout::Practice.view_distance(10.), 10.);
    }

    #[test]
    fn reusing_prop_slots_preserves_each_location_and_label() {
        let map = MapDef::practice();
        let slots = prop_slots(&map);
        let total: usize = prop_layouts(&map).map(|(_, props)| props.len()).sum();
        assert!(slots.len() < total);
        // 同時に必要となる最大数より多く同じ小物を確保しない。
        for slot in &slots {
            let required = prop_layouts(&map)
                .map(|(_, props)| {
                    props
                        .iter()
                        .filter(|p| {
                            p.kind == slot.kind
                                && (p.position.y == 0.) == slot.ground
                                && (p.kind == PropKind::ContainerSteel && p.position.x > 0.)
                                    == slot.other
                        })
                        .count()
                })
                .max()
                .unwrap();
            let allocated = slots
                .iter()
                .filter(|s| s.kind == slot.kind && s.ground == slot.ground && s.other == slot.other)
                .count();
            assert_eq!(allocated, required);
        }
        for (layout, props) in prop_layouts(&map) {
            let used = slots
                .iter()
                .flat_map(|slot| {
                    slot.locations
                        .iter()
                        .filter(move |(id, _)| *id == layout)
                        .map(move |(_, at)| (slot, *at))
                })
                .collect::<Vec<_>>();
            assert_eq!(props.len(), used.len());
            for prop in props {
                let matches = used
                    .iter()
                    .filter(|(slot, t)| {
                        slot.kind == prop.kind
                            && t.translation == prop.position
                            && slot.ground == (prop.position.y == 0.)
                            && slot.other
                                == (prop.kind == PropKind::ContainerSteel && prop.position.x > 0.)
                            && t.rotation
                                == Quat::from_rotation_y(
                                    f32::from(prop.quarter_turns % 4) * FRAC_PI_2,
                                )
                    })
                    .count();
                assert_eq!(matches, 1);
            }
        }
    }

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
    fn practice_spawn_connects_to_both_covered_walkways_and_the_rear_yard() {
        let map = MapDef::practice();
        let world = map.collision().0;
        let walk = |from: Vec3, to: Vec3| {
            let steps = (from.distance(to) * 4.).ceil() as u32;
            for i in 0..=steps {
                let position = from.lerp(to, i as f32 / steps as f32);
                let body = player_aabb(
                    &PlayerState {
                        position,
                        ..default()
                    },
                    &MoveTuning::DEFAULT,
                );
                assert!(
                    world
                        .boxes
                        .iter()
                        .all(|b| !body.min.cmplt(b.max).all() || !body.max.cmpgt(b.min).all()),
                    "練習場の通路 {position}"
                );
            }
        };
        let opening = Vec3::new(0., 0., 8.4);
        walk(map.spawn.position, opening);
        for x in [-24., 24.] {
            walk(opening, opening.with_x(x));
            walk(Vec3::new(x, 0., 25.), Vec3::new(x, 0., -33.));
        }
        walk(Vec3::new(-24., 0., 25.), Vec3::new(24., 0., 25.));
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
