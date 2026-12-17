//! フレームごとの入力を、視点と固定刻みで使う操作に変換する。

use std::f32::consts::{PI, TAU};

use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use crate::{
    ClientSet,
    settings::{Control, ControlSettings, Settings},
};

#[derive(Resource, Debug, Default)]
pub struct CursorGrab(pub bool);

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct LookAngles {
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct PlayerIntent {
    pub forward: f32,
    pub right: f32,
    pub sprint: bool,
    pub aim: bool,
    pub crouch: bool,
    pub prone: bool,
    pub jump_pressed: bool,
    pub fire_held: bool,
    pub fire_pressed: bool,
    pub reload_pressed: bool,
}

pub struct ClientInputPlugin;

impl Plugin for ClientInputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CursorGrab>()
            .init_resource::<LookAngles>()
            .init_resource::<PlayerIntent>()
            .init_resource::<crate::weapon::Sights>()
            .add_systems(PreUpdate, collect_input.in_set(ClientSet::CollectInput))
            .add_systems(FixedPostUpdate, clear_weapon_presses);
    }
}

fn collect_input(
    (keys, mouse): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>),
    (motion, settings, sights): (
        Res<AccumulatedMouseMotion>,
        Res<Settings>,
        Res<crate::weapon::Sights>,
    ),
    mut grab: ResMut<CursorGrab>,
    mut look: ResMut<LookAngles>,
    mut intent: ResMut<PlayerIntent>,
    mut suppress_fire: Local<bool>,
    round: Option<Res<crate::round::Round>>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        grab.0 = false;
        *intent = PlayerIntent::default();
        return;
    }
    let was_grabbed = grab.0;
    let just_grabbed = round.is_some() && grab.is_changed() && was_grabbed;
    let left_pressed = mouse.just_pressed(MouseButton::Left);
    let left_held = mouse.pressed(MouseButton::Left);
    if just_grabbed {
        // メニューから押し続けている場合だけ抑制し、開始後の新しい押下は通す。
        *suppress_fire = left_held && !left_pressed;
    }
    if left_pressed {
        *suppress_fire = !was_grabbed;
        if !was_grabbed {
            grab.0 = true;
        }
    }
    if !grab.0 {
        *intent = PlayerIntent::default();
        return;
    }

    use Control::*;
    let binding = &settings.controls.bindings;
    intent.forward = key_axis(&keys, binding.key(Forward), binding.key(Back));
    intent.right = key_axis(&keys, binding.key(Right), binding.key(Left));
    intent.aim = mouse.pressed(MouseButton::Right);
    intent.sprint = !intent.aim && keys.pressed(binding.key(Sprint));
    intent.prone = keys.pressed(binding.key(Prone));
    intent.crouch = keys.pressed(binding.key(Crouch))
        || (binding.use_crouch_alias() && keys.pressed(KeyCode::KeyC));
    intent.jump_pressed |= keys.just_pressed(binding.key(Jump));
    intent.reload_pressed |= keys.just_pressed(binding.key(Reload));

    // 捕捉に使った押下は、ボタンを離すまで射撃に使わない。
    if !left_held {
        *suppress_fire = false;
    }
    intent.fire_held = left_held && !*suppress_fire;
    // 一刻みの間に複数回クリックしても、押下は一回分として渡す。
    intent.fire_pressed |= was_grabbed && left_pressed;

    // 捕捉前にたまったマウス移動で視点が跳ねるのを防ぐ。
    if was_grabbed && !just_grabbed {
        apply_mouse_look(
            &mut look,
            &settings.controls,
            motion.delta * sights.scale(0),
        );
    }
}

fn key_axis(keys: &ButtonInput<KeyCode>, positive: KeyCode, negative: KeyCode) -> f32 {
    f32::from(u8::from(keys.pressed(positive))) - f32::from(u8::from(keys.pressed(negative)))
}

fn apply_mouse_look(look: &mut LookAngles, controls: &ControlSettings, delta: Vec2) {
    if delta == Vec2::ZERO || !delta.is_finite() {
        return;
    }
    let invert = if controls.invert_y { -1.0 } else { 1.0 };
    let yaw = (look.yaw - delta.x * controls.mouse_sensitivity + PI).rem_euclid(TAU) - PI;
    look.yaw = if yaw < PI { yaw } else { -PI };
    look.pitch = (look.pitch - delta.y * controls.mouse_sensitivity * invert)
        .clamp(-controls.pitch_limit, controls.pitch_limit);
}

fn clear_weapon_presses(mut intent: ResMut<PlayerIntent>) {
    // 固定刻みの処理全体で押下を参照できるようにしてから消費する。
    if intent.fire_pressed || intent.reload_pressed {
        intent.fire_pressed = false;
        intent.reload_pressed = false;
    }
}

pub struct CursorWindowPlugin;

impl Plugin for CursorWindowPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, sync_cursor_window.after(ClientSet::CollectInput));
    }
}

pub(crate) fn sync_cursor_window(
    grab: Res<CursorGrab>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let mode = if grab.0 {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
    if cursor.grab_mode != mode || cursor.visible == grab.0 {
        cursor.grab_mode = mode;
        cursor.visible = !grab.0;
    }
}
