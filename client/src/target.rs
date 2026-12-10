//! 練習用の的の体力、復活、命中時の表示を扱う。

use bevy::prelude::*;
use edge_shared::movement::Aabb;

use crate::{ClientSet, SimSet, hit::TargetVolume, map::MapDef};

const TARGET_HEALTH: f32 = 100.0;
const RESPAWN_SECONDS: f32 = 3.0;
const FLASH_SECONDS: f32 = 0.12;

#[derive(Component, Debug)]
pub struct Target {
    pub id: u32,
    pub aabb: Aabb,
    pub health: f32,
    pub max_health: f32,
    pub down_remaining: Option<f32>,
}

impl Target {
    pub(crate) fn volume(&self) -> Option<TargetVolume> {
        self.down_remaining.is_none().then_some(TargetVolume {
            id: self.id,
            aabb: self.aabb,
        })
    }

    pub(crate) fn take_damage(&mut self, damage: f32) -> TargetHit {
        self.health = (self.health - damage).max(0.0);
        let destroyed = self.health == 0.0;
        if destroyed {
            self.down_remaining = Some(RESPAWN_SECONDS);
        }
        TargetHit {
            id: self.id,
            damage,
            destroyed,
        }
    }
}

#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct TargetHit {
    pub id: u32,
    pub damage: f32,
    pub destroyed: bool,
}

pub struct TargetPlugin;

impl Plugin for TargetPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<TargetHit>()
            .add_systems(Startup, spawn_targets)
            .add_systems(FixedUpdate, advance_targets.in_set(SimSet::Advance));
    }
}

fn spawn_targets(mut commands: Commands, map: Res<MapDef>) {
    for (id, def) in (0..).zip(&map.targets) {
        commands.spawn(Target {
            id,
            aabb: Aabb::from_center_half_extents(def.position, def.size * 0.5),
            health: TARGET_HEALTH,
            max_health: TARGET_HEALTH,
            down_remaining: None,
        });
    }
}

pub(crate) fn advance_targets(mut targets: Query<&mut Target>, time: Res<Time<Fixed>>) {
    for mut target in &mut targets {
        let Some(remaining) = target.down_remaining else {
            continue;
        };
        let remaining = remaining - time.delta_secs();
        // f32 の累積誤差を吸収して、3 秒になる刻みで復活させる。
        if remaining <= 0.000_01 {
            target.health = target.max_health;
            target.down_remaining = None;
        } else {
            target.down_remaining = Some(remaining);
        }
    }
}

pub struct TargetRenderPlugin;

impl Plugin for TargetRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, attach_target_meshes)
            .add_systems(PostUpdate, present_targets.in_set(ClientSet::Present));
    }
}

#[derive(Resource)]
struct TargetMaterials {
    normal: Handle<StandardMaterial>,
    flash: Handle<StandardMaterial>,
}

#[derive(Component, Default)]
struct TargetFlash(f32);

fn attach_target_meshes(
    mut commands: Commands,
    targets: Query<(Entity, &Target)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let normal = materials.add(Color::srgb(0.64, 0.21, 0.14));
    let flash = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.80, 0.47),
        emissive: LinearRgba::rgb(1.7, 0.62, 0.16),
        ..default()
    });
    for (entity, target) in &targets {
        let size = target.aabb.max - target.aabb.min;
        let center = target.aabb.min + size * 0.5;
        commands.entity(entity).insert((
            Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
            MeshMaterial3d(normal.clone()),
            Transform::from_translation(center),
            TargetFlash::default(),
        ));
    }
    commands.insert_resource(TargetMaterials { normal, flash });
}

fn present_targets(
    time: Res<Time>,
    materials: Res<TargetMaterials>,
    mut hits: MessageReader<TargetHit>,
    mut targets: Query<(
        &Target,
        &mut TargetFlash,
        &mut MeshMaterial3d<StandardMaterial>,
        &mut Visibility,
    )>,
) {
    for (_, mut flash, _, _) in &mut targets {
        if flash.0 > 0.0 {
            flash.0 = (flash.0 - time.delta_secs()).max(0.0);
        }
    }
    for hit in hits.read() {
        if let Some((_, mut flash, _, _)) =
            targets.iter_mut().find(|(target, ..)| target.id == hit.id)
        {
            flash.0 = if hit.destroyed { 0.0 } else { FLASH_SECONDS };
        }
    }
    for (target, flash, mut material, mut visibility) in &mut targets {
        let visible = if target.down_remaining.is_some() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        visibility.set_if_neq(visible);
        let handle = if flash.0 > 0.0 {
            &materials.flash
        } else {
            &materials.normal
        };
        if material.0 != *handle {
            material.0 = handle.clone();
        }
    }
}
