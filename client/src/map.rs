//! マップの箱を当たり判定と見た目に使う。

use bevy::prelude::*;
use edge_shared::movement::{Aabb, CollisionWorld};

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

#[derive(Debug)]
pub struct PropDef {
    pub glb_path: &'static str,
    /// 底面の中心（m）。
    pub position: Vec3,
    pub yaw: f32,
    /// 当たり判定に使うワールド座標の箱。
    pub aabb: Aabb,
}

#[derive(Debug)]
pub struct TargetDef {
    /// 的の箱の中心（m）。
    pub position: Vec3,
    pub size: Vec3,
}

impl MapDef {
    pub fn practice() -> Self {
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
            props: Vec::new(),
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
        boxes.extend(self.props.iter().map(|prop| prop.aabb));
        MapCollision(CollisionWorld { floor_y, boxes })
    }
}

fn solid(look: SolidLook, min: [f32; 3], max: [f32; 3]) -> SolidDef {
    SolidDef {
        aabb: Aabb::from_min_max(Vec3::from_array(min), Vec3::from_array(max)),
        look,
    }
}

pub struct MapPlugin;

impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        let map = MapDef::practice();
        app.insert_resource(map.collision())
            .insert_resource(map.spawn)
            .insert_resource(map);
    }
}

pub struct MapRenderPlugin;

impl Plugin for MapRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_map_meshes);
    }
}

fn spawn_map_meshes(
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
            Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
            MeshMaterial3d(materials.add(color)),
            Transform::from_translation(center),
        ));
    }

    commands.insert_resource(GlobalAmbientLight {
        brightness: 120.0,
        ..default()
    });
    commands.spawn((
        DirectionalLight {
            illuminance: 2500.0,
            ..default()
        },
        Transform::IDENTITY.looking_to(Vec3::new(-0.5, -1.0, -0.4), Vec3::Y),
    ));
}
