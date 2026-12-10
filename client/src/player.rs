//! 共有の移動計算とフレームごとの表示をつなぐ。

use std::mem;

use bevy::prelude::*;
use edge_shared::movement::{MoveInput, MoveTuning, PlayerState, eye_height, step};

use crate::{
    ClientSet, SimSet,
    input::{LookAngles, PlayerIntent},
    map::{MapCollision, SpawnPoint},
    settings::Settings,
};

/// サーバーと固定刻みを合わせるときは、ここの周波数（Hz）をそろえる。
pub const SIM_HZ: f64 = 60.0;

#[derive(Resource, Debug, Default)]
pub struct SimTick(pub u64);

#[derive(Resource, Debug, Default)]
pub struct MoveTuningRes(pub MoveTuning);

#[derive(Resource, Debug, Default)]
pub struct ViewKick {
    pub pitch: f32,
    pub yaw: f32,
}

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

#[derive(Component, Debug)]
pub struct EyeHeightSmoothing(pub f32);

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
    let state = PlayerState {
        position: spawn.position,
        on_ground: spawn.position.y == collision.0.floor_y,
        ..default()
    };
    look.yaw = spawn.yaw;
    commands.spawn((
        Player,
        SimState {
            previous: state,
            current: state,
        },
        EyeHeightSmoothing(eye_height(&state, &tuning.0)),
        Transform::from_translation(state.position),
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
    player: Single<(&SimState, &mut Transform, &mut EyeHeightSmoothing), With<Player>>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    tuning: Res<MoveTuningRes>,
) {
    let (state, mut transform, mut eye) = player.into_inner();
    transform.translation = state
        .previous
        .position
        .lerp(state.current.position, fixed.overstep_fraction());
    // 毎秒の変化率を基準にして、描画周期が違っても同じように目線を動かす。
    const EYE_RESPONSE: f32 = 18.0;
    let target = eye_height(&state.current, &tuning.0);
    eye.0 += (target - eye.0) * (1.0 - (-EYE_RESPONSE * time.delta_secs()).exp());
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
            ..default()
        }),
    ));
}

fn present_camera(
    mut camera: Single<&mut Transform, (With<PlayerCamera>, Without<Player>)>,
    player: Single<(&Transform, &EyeHeightSmoothing), With<Player>>,
    look: Res<LookAngles>,
    kick: Res<ViewKick>,
) {
    let (feet, eye) = player.into_inner();
    camera.translation = feet.translation + Vec3::Y * eye.0;
    camera.rotation = kick.rotation(&look);
}
