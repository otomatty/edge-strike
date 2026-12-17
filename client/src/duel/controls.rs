//! 2人目の入力と、固定刻みで動く練習相手。
use super::{Opponent, route::Route};
use crate::{
    round::{Round, Screen},
    settings::CpuLevel,
};
use bevy::{input::keyboard::Key, prelude::*};
use edge_shared::{
    duel::{Arena, Fighter, Input, TICKS_PER_SECOND, clear_path},
    movement::{CollisionWorld, MoveInput, MoveTuning},
    weapon::WeaponInput,
};

#[derive(Default, Resource)]
pub(crate) struct SecondInput {
    input: Input,
    look: Vec2,
    pub(crate) aim: bool,
}

impl SecondInput {
    pub(super) fn consume(&mut self, fighter: &Fighter) -> Input {
        let mut input = self.input;
        input.movement.yaw = fighter.yaw - self.look.x * 2.4 / TICKS_PER_SECOND as f32;
        input.movement.pitch = fighter.pitch + self.look.y * 1.8 / TICKS_PER_SECOND as f32;
        self.input.movement.jump = false;
        self.input.weapon.trigger_pressed = false;
        self.input.weapon.reload_pressed = false;
        input
    }
}

pub(crate) fn collect_second(
    round: Res<Round>,
    keys: Res<ButtonInput<KeyCode>>,
    logical: Res<ButtonInput<Key>>,
    pads: Query<&Gamepad>,
    sights: Res<crate::weapon::Sights>,
    mut second: ResMut<SecondInput>,
) {
    if round.screen != Screen::Playing
        || round
            .duel()
            .is_none_or(|duel| duel.opponent != Opponent::Local)
    {
        *second = default();
        return;
    }
    use GamepadButton as Pad;
    use KeyCode::*;
    let pad = pads.iter().next();
    let axis = |plus: bool, minus: bool| f32::from(u8::from(plus)) - f32::from(u8::from(minus));
    // リモート環境などで物理コードが届かない矢印も受理する。両方届いても1回分。
    let arrow = |code, key| keys.pressed(code) || logical.pressed(key);
    let held = |key, button| keys.pressed(key) || pad.is_some_and(|p| p.pressed(button));
    let pressed =
        |key, button| keys.just_pressed(key) || pad.is_some_and(|p| p.just_pressed(button));
    let movement = Vec2::new(
        axis(
            arrow(ArrowRight, Key::ArrowRight),
            arrow(ArrowLeft, Key::ArrowLeft),
        ),
        axis(
            arrow(ArrowUp, Key::ArrowUp),
            arrow(ArrowDown, Key::ArrowDown),
        ),
    ) + pad.map_or(Vec2::ZERO, Gamepad::left_stick);
    let stick = pad.map_or(Vec2::ZERO, Gamepad::right_stick);
    second.look = (Vec2::new(
        axis(keys.pressed(KeyL), keys.pressed(KeyJ)),
        axis(keys.pressed(KeyI), keys.pressed(KeyK)),
    ) + stick * stick.length())
    .clamp_length_max(1.)
        * sights.scale(1);
    second.aim = held(ControlRight, Pad::LeftTrigger2);
    let sprint = !second.aim && held(ShiftRight, Pad::LeftThumb);
    let input = &mut second.input;
    input.movement.forward = movement.y;
    input.movement.right = movement.x;
    input.movement.sprint = sprint;
    input.movement.crouch = held(KeyM, Pad::East);
    input.movement.prone = held(Comma, Pad::RightThumb);
    input.movement.jump |= pressed(KeyN, Pad::South);
    input.weapon.trigger_held = held(KeyU, Pad::RightTrigger2);
    input.weapon.trigger_pressed |= pressed(KeyU, Pad::RightTrigger2);
    input.weapon.reload_pressed |= pressed(KeyO, Pad::West);
}

#[derive(Default)]
pub(super) struct Pilot {
    ticks: u32,
    visible_ticks: u32,
    last_seen: Option<Vec3>,
    route: Option<Route>,
}

impl Pilot {
    pub(super) fn new(
        opponent: Opponent,
        arena: Arena,
        world: &CollisionWorld,
        tuning: &MoveTuning,
    ) -> Self {
        Self {
            route: (opponent == Opponent::Cpu).then(|| Route::new(arena, world, tuning)),
            ..default()
        }
    }

    pub(super) fn input(
        &mut self,
        cpu: &Fighter,
        other: &Fighter,
        world: &CollisionWorld,
        level: CpuLevel,
    ) -> Input {
        if !cpu.alive() || !other.alive() {
            self.ticks = 0;
            self.visible_ticks = 0;
            self.last_seen = None;
            if let Some(route) = self.route.as_mut() {
                route.clear();
            }
            return Input {
                movement: MoveInput {
                    yaw: cpu.yaw,
                    pitch: cpu.pitch,
                    ..default()
                },
                ..default()
            };
        }
        self.ticks += 1;
        let center = other.body.position + Vec3::Y * (other.body.eye_height * 0.72);
        let visible = clear_path(cpu.eye(), center, world);
        if visible {
            self.last_seen = Some(center);
            self.visible_ticks += 1;
        } else {
            self.visible_ticks = 0;
        }
        let target = self.last_seen.unwrap_or(center);
        let delta = target - cpu.eye();
        let distance = delta.xz().length();
        let desired_yaw = (-delta.x).atan2(-delta.z);
        let difference = desired_yaw - cpu.yaw;
        let turn = difference.sin().atan2(difference.cos());
        let yaw = cpu.yaw + turn.clamp(-0.055, 0.055);
        let pitch = cpu.pitch + (delta.y.atan2(distance) - cpu.pitch).clamp(-0.035, 0.035);
        // どの難度でも同じルールを使い、相手を見つけてからの猶予と次の操作までの間隔を変える。
        let (reaction, interval) = match level {
            CpuLevel::Easy => (120, 86),
            CpuLevel::Normal => (80, 58),
            CpuLevel::Hard => (42, 34),
        };
        let fire = self.visible_ticks >= reaction
            && (self.visible_ticks - reaction).is_multiple_of(interval)
            && turn.abs() < 0.12
            && other.shield_ticks == 0;
        let forward = if !visible || distance > 14.0 {
            0.85
        } else if distance < 5.0 {
            -0.7
        } else {
            0.0
        };
        let side = if (self.ticks / 85).is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let blocked = cpu.body.velocity.xz().length() < 0.5 && forward > 0.;
        if !visible && distance < 1.0 {
            self.last_seen = None;
        }
        let mut movement = MoveInput {
            yaw,
            pitch,
            forward,
            right: if self.ticks < 40 {
                0.
            } else if !visible {
                0.85 * side
            } else {
                0.5 * side
            },
            jump: blocked && self.ticks.is_multiple_of(45),
            ..default()
        };
        // 建物を回り込むときは視線と移動方向を分ける。
        if let Some(route) = self.route.as_mut() {
            if !visible || distance > 14. {
                let destination = target + (other.body.position - center);
                if let Some(dir) = route.direction(cpu.body.position, destination) {
                    let (s, c) = yaw.sin_cos();
                    movement.forward = -s * dir.x - c * dir.y;
                    movement.right = c * dir.x - s * dir.y;
                    movement.jump = false;
                } else {
                    self.last_seen = None;
                }
            } else {
                route.clear();
            }
        }
        Input {
            loadout: cpu.loadout,
            movement,
            weapon: WeaponInput {
                trigger_pressed: fire,
                ..default()
            },
        }
    }
}
