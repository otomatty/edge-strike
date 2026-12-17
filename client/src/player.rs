//! 共有の移動計算とフレームごとの表示をつなぐ。

use std::mem;

use bevy::prelude::*;
use edge_shared::movement::{MoveInput, MoveTuning, PlayerState, step, target_eye_height};

use crate::{
    ClientSet, SimSet,
    input::{LookAngles, PlayerIntent},
    map::{MapCollision, SpawnPoint},
    settings::Settings,
};

/// サーバーと固定刻みを合わせるときは、ここの周波数（Hz）をそろえる。
pub const SIM_HZ: f64 = edge_shared::duel::TICKS_PER_SECOND as f64;

#[derive(Resource, Debug, Default)]
pub struct SimTick(pub u64);

#[derive(Resource, Debug, Default)]
pub struct MoveTuningRes(pub MoveTuning);

#[derive(Resource, Debug, Default, Deref, DerefMut)]
pub struct ViewKick(pub edge_shared::weapon::Recoil);

impl ViewKick {
    pub(crate) fn rotation(&self, look: &LookAngles) -> Quat {
        Quat::from_euler(
            EulerRot::YXZ,
            look.yaw + self.yaw,
            look.pitch + self.pitch,
            0.0,
        )
    }
}

#[derive(Component)]
pub struct Player;

#[derive(Component, Debug)]
pub struct SimState {
    pub previous: PlayerState,
    pub current: PlayerState,
}

impl SimState {
    pub(crate) fn at_spawn(
        spawn: &SpawnPoint,
        collision: &MapCollision,
        tuning: &MoveTuningRes,
    ) -> Self {
        let state = PlayerState {
            position: spawn.position,
            on_ground: spawn.position.y == collision.0.floor_y,
            eye_height: target_eye_height(false, &tuning.0),
            ..default()
        };
        Self {
            previous: state,
            current: state,
        }
    }
}

#[derive(Component)]
pub struct PlayerCamera;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(SIM_HZ))
            .init_resource::<SimTick>()
            .init_resource::<MoveTuningRes>()
            .init_resource::<ViewKick>()
            .add_systems(Startup, spawn_player)
            .add_systems(FixedUpdate, advance_player.in_set(SimSet::Advance))
            .add_systems(PostUpdate, present_player.in_set(ClientSet::Present));
    }
}

fn spawn_player(
    mut commands: Commands,
    spawn: Res<SpawnPoint>,
    collision: Res<MapCollision>,
    tuning: Res<MoveTuningRes>,
    mut look: ResMut<LookAngles>,
) {
    look.yaw = spawn.yaw;
    commands.spawn((
        Player,
        SimState::at_spawn(&spawn, &collision, &tuning),
        Transform::from_translation(spawn.position),
    ));
}

pub(crate) fn advance_player(
    mut state: Single<&mut SimState, With<Player>>,
    mut tick: ResMut<SimTick>,
    mut intent: ResMut<PlayerIntent>,
    look: Res<LookAngles>,
    time: Res<Time<Fixed>>,
    collision: Res<MapCollision>,
    tuning: Res<MoveTuningRes>,
) {
    let input = MoveInput {
        forward: intent.forward,
        right: intent.right,
        jump: mem::take(&mut intent.jump_pressed),
        sprint: intent.sprint,
        crouch: intent.crouch,
        prone: intent.prone,
        yaw: look.yaw,
        pitch: look.pitch,
    };
    state.previous = state.current;
    state.current = step(
        &state.previous,
        &input,
        time.delta_secs(),
        &collision.0,
        &tuning.0,
    );
    tick.0 += 1;
}

fn present_player(
    player: Single<(&SimState, &mut Transform), With<Player>>,
    fixed: Res<Time<Fixed>>,
) {
    let (state, mut transform) = player.into_inner();
    transform.translation = state
        .previous
        .position
        .lerp(state.current.position, fixed.overstep_fraction());
}

pub struct PlayerCameraPlugin;

impl Plugin for PlayerCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_camera).add_systems(
            PostUpdate,
            present_camera
                .after(present_player)
                .in_set(ClientSet::Present),
        );
    }
}

pub(crate) fn spawn_camera(mut commands: Commands, settings: Res<Settings>) {
    commands.spawn((
        PlayerCamera,
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: settings.graphics.fov_degrees.to_radians(),
            near: 0.04,
            ..default()
        }),
    ));
}

pub(crate) fn present_camera(
    mut camera: Single<&mut Transform, (With<PlayerCamera>, Without<Player>)>,
    player: Single<(&Transform, &SimState), With<Player>>,
    fixed: Res<Time<Fixed>>,
    look: Res<LookAngles>,
    kick: Res<ViewKick>,
) {
    let (feet, state) = player.into_inner();
    let eye = state.previous.eye_height
        + (state.current.eye_height - state.previous.eye_height) * fixed.overstep_fraction();
    camera.translation = feet.translation + Vec3::Y * eye;
    camera.rotation = kick.rotation(&look);
}
