//! 2人目の入力と、固定刻みで動く練習相手。
use super::{Opponent, route::Route};
use crate::{
    round::{Round, Screen},
    settings::CpuLevel,
};
use bevy::{input::keyboard::Key, prelude::*};
use edge_shared::{
    duel::{Arena, Fighter, Input, TICKS_PER_SECOND, clear_path, relative_seat},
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

#[derive(Clone)]
pub(super) struct Pilot {
    ticks: u32,
    visible_ticks: u32,
    delay: u32,
    burst_left: u32,
    last_seen: Option<Vec3>,
    route: Route,
    focus: Option<usize>,
}

impl Pilot {
    pub(super) fn group(
        opponent: Opponent,
        arena: Arena,
        world: &CollisionWorld,
        tuning: &MoveTuning,
    ) -> Vec<Self> {
        let count = match opponent {
            Opponent::Cpu => 1,
            Opponent::CpuTeam => 3,
            _ => return Vec::new(),
        };
        vec![
            Self {
                ticks: 0,
                visible_ticks: 0,
                delay: 0,
                burst_left: 0,
                last_seen: None,
                focus: None,
                route: Route::new(arena, world, tuning),
            };
            count
        ]
    }

    fn aim_at(target: &Fighter) -> Vec3 {
        target.body.position + Vec3::Y * (target.body.eye_height * 0.72)
    }

    // 視界にいる相手を優先する。すでに追いかけている相手がいるときは、
    // 別の敵が少し近づくたびに視線や反応時間をリセットしない。
    fn choose(&self, seat: usize, players: &[Fighter], world: &CollisionWorld) -> usize {
        let eye = players[seat].eye();
        let priority = |i: usize| {
            let target = &players[i];
            if !target.alive() {
                return (3, f32::INFINITY);
            }
            let aim = Self::aim_at(target);
            if !clear_path(eye, aim, world) {
                return (2, if self.focus == Some(i) { 0. } else { 1. });
            }
            let retained = if self.focus == Some(i) { 0.64 } else { 1. };
            (
                u8::from(target.shield_ticks != 0),
                eye.distance_squared(aim) * retained,
            )
        };
        let first = relative_seat(seat, 1);
        let second = relative_seat(seat, 3);
        if priority(second) < priority(first) {
            second
        } else {
            first
        }
    }

    pub(super) fn team_input(
        &mut self,
        seat: usize,
        players: &[Fighter],
        world: &CollisionWorld,
        level: CpuLevel,
    ) -> Input {
        let cpu = &players[seat];
        let target = self.choose(seat, players, world);
        if self.focus != Some(target) {
            self.focus = Some(target);
            self.last_seen = None;
            self.visible_ticks = 0;
            self.route.clear();
        }
        if self.visible_ticks == 0 {
            // 同じ敵の相対席は味方の一方からは1、もう一方からは3。陣営を交換しても変わらない。
            // 追加の待ち時間を偶数（0〜18）と奇数（1〜17）に分け、復活で ticks がずれても重ねない。
            let parity = (relative_seat(seat, target) / 2) as u32;
            let slot = ((self.ticks + 1) * 11 + parity * 7) % (10 - parity);
            self.delay = 2 * slot + parity;
        }
        let mut input = self.input(cpu, &players[target], world, level);
        // 同じ狭い通路に入った時に味方と一体になってしまうのを避ける。
        let teammate = &players[relative_seat(seat, 2)];
        let offset = cpu.body.position - teammate.body.position;
        if cpu.alive() && teammate.alive() && offset.length_squared() < 1.1 * 1.1 {
            let (s, c) = input.movement.yaw.sin_cos();
            let away = offset.xz().normalize_or_zero();
            let lateral = away.x * c - away.y * s;
            input.movement.right = (input.movement.right + lateral).clamp(-1., 1.);
        }
        input
    }

    pub(super) fn input(
        &mut self,
        cpu: &Fighter,
        other: &Fighter,
        world: &CollisionWorld,
        level: CpuLevel,
    ) -> Input {
        if !cpu.alive() || !other.alive() {
            self.burst_left = 0;
            self.ticks = 0;
            self.visible_ticks = 0;
            self.last_seen = None;
            self.route.clear();
            self.focus = None;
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
        let center = Self::aim_at(other);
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
        let reaction = reaction + self.delay;
        let ready = self.visible_ticks >= reaction && turn.abs() < 0.12 && other.shield_ticks == 0;
        let fire = ready && (self.visible_ticks - reaction).is_multiple_of(interval);
        // 連射銃は0.15秒だけ引き金を引く。弾数と反動、装填中の扱いは通常の武器処理に任せる。
        if !ready {
            self.burst_left = 0;
        } else if fire && cpu.loadout.spec().automatic {
            self.burst_left = TICKS_PER_SECOND * 15 / 100;
        }
        let hold = self.burst_left > 0;
        self.burst_left = self.burst_left.saturating_sub(1);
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
        let route = &mut self.route;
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
        Input {
            loadout: cpu.loadout,
            movement,
            weapon: WeaponInput {
                trigger_pressed: fire,
                trigger_held: hold,
                ..default()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use edge_shared::{duel::Duel, movement::Aabb};

    fn training() -> (Pilot, Vec<Fighter>, CollisionWorld) {
        let arena = Arena::Basin;
        let world = arena.site().collision();
        let tuning = MoveTuning::DEFAULT;
        let mut pilots = Pilot::group(Opponent::CpuTeam, arena, &world, &tuning);
        assert_eq!(pilots.len(), 3);
        let mut players = Duel::squad(arena, &world, &tuning).fighters().to_vec();
        players[1].body.position = Vec3::ZERO;
        players[1].yaw = 0.;
        players[0].body.position = Vec3::new(0., 0., -6.);
        players[2].body.position = Vec3::new(4., 0., -8.);
        players[3].body.position = Vec3::new(1.2, 0., 0.);
        (pilots.remove(0), players, CollisionWorld::default())
    }

    #[test]
    fn cpu_team_prefers_clear_targets_and_resets_when_the_target_changes() {
        let (mut pilot, mut players, mut world) = training();
        for _ in 0..20 {
            pilot.team_input(1, &players, &world, CpuLevel::Normal);
        }
        // 一番近い3番の味方は狙わない。遠くの敵にも射線が通る。
        assert_eq!(pilot.focus, Some(0));
        assert_eq!(pilot.visible_ticks, 20);
        players[0].shield_ticks = 60;
        assert_eq!(pilot.choose(1, &players, &world), 2);
        players[0].shield_ticks = 0;
        world.boxes.push(Aabb::from_min_max(
            Vec3::new(-0.4, 0., -3.5),
            Vec3::new(0.4, 3., -2.5),
        ));
        let input = pilot.team_input(1, &players, &world, CpuLevel::Normal);
        assert_eq!(pilot.focus, Some(2));
        assert_eq!(pilot.visible_ticks, 1);
        assert!(!input.weapon.trigger_pressed);
        players[2].health = 0;
        assert_eq!(pilot.choose(1, &players, &world), 0);
        players[0].health = 0;
        let idle = pilot.team_input(1, &players, &world, CpuLevel::Normal);
        assert_eq!(pilot.focus, None);
        assert!(!idle.weapon.trigger_pressed);
    }

    #[test]
    fn cpu_fires_short_bursts_at_the_weapons_own_rate() {
        use edge_shared::weapon::{WeaponKind, WeaponState};

        let (base, players, world) = training();
        for (level, reaction, interval) in [
            (CpuLevel::Easy, 120, 86),
            (CpuLevel::Normal, 80, 58),
            (CpuLevel::Hard, 42, 34),
        ] {
            for (kind, offsets) in [
                (WeaponKind::Kite, &[0, 5][..]),
                (WeaponKind::Moth, &[0, 4, 8]),
                (WeaponKind::Wren, &[0]),
            ] {
                let mut pilot = base.clone();
                let mut cpu = players[1].clone();
                cpu.loadout = kind;
                let spec = kind.spec();
                cpu.weapon = WeaponState::new(&spec);
                let mut fired = Vec::new();
                for tick in 1..reaction + 2 * interval {
                    let input = pilot.input(&cpu, &players[0], &world, level);
                    let before = cpu.weapon.shots_fired;
                    cpu.weapon
                        .tick(&spec, input.weapon, 1. / TICKS_PER_SECOND as f32);
                    if cpu.weapon.shots_fired != before {
                        fired.push(tick);
                    }
                }
                let expected: Vec<_> = [reaction, reaction + interval]
                    .into_iter()
                    .flat_map(|start| offsets.iter().map(move |dt| start + dt))
                    .collect();
                assert_eq!(fired, expected, "{kind:?} {level:?}");
            }
        }
    }

    #[test]
    fn cover_breaks_the_burst_and_restarts_the_reaction_time() {
        let (mut pilot, players, mut world) = training();
        let cpu = &players[1];
        let target = &players[0];
        let shoot = |pilot: &mut Pilot, world: &CollisionWorld| {
            pilot.input(cpu, target, world, CpuLevel::Hard).weapon
        };
        for _ in 0..41 {
            shoot(&mut pilot, &world);
        }
        assert!(shoot(&mut pilot, &world).trigger_held);
        assert_eq!(pilot.last_seen, Some(Pilot::aim_at(target)));
        world.boxes.push(Aabb::from_min_max(
            Vec3::new(-0.4, 0., -3.5),
            Vec3::new(0.4, 3., -2.5),
        ));
        assert!(!shoot(&mut pilot, &world).trigger_held);
        world.boxes.clear();
        for _ in 0..41 {
            let weapon = shoot(&mut pilot, &world);
            assert!(!weapon.trigger_pressed && !weapon.trigger_held);
        }
        assert!(shoot(&mut pilot, &world).trigger_pressed);
    }

    #[test]
    fn cpu_never_resumes_a_cancelled_burst() {
        let (mut pilot, players, world) = training();
        let mut target = players[0].clone();
        let mut cpu = players[1].clone();
        let mut next = |cpu: &Fighter, target: &Fighter| {
            pilot.input(cpu, target, &world, CpuLevel::Hard).weapon
        };
        for _ in 0..41 {
            assert!(!next(&cpu, &target).trigger_held);
        }
        assert!(next(&cpu, &target).trigger_held);
        target.shield_ticks = 1;
        assert!(!next(&cpu, &target).trigger_held);
        target.shield_ticks = 0;
        for _ in 0..32 {
            let input = next(&cpu, &target);
            assert!(!input.trigger_pressed && !input.trigger_held);
        }
        assert!(next(&cpu, &target).trigger_held);
        cpu.health = 0;
        assert!(!next(&cpu, &target).trigger_held);
        cpu.health = 100;
        assert!(!next(&cpu, &target).trigger_held);
    }

    #[test]
    fn swapping_teams_preserves_reaction_and_respawning_cannot_sync_teammates() {
        let (pilot, players, world) = training();
        let first_shot = |seat, target, ticks| {
            let mut lineup = vec![players[2].clone(); 4];
            lineup[seat] = players[1].clone();
            lineup[target] = players[0].clone();
            lineup[relative_seat(seat, 2)] = players[3].clone();
            let mut bot = pilot.clone();
            // 片方だけが復活したときは、生存してからの刻みが異なる。
            bot.ticks = ticks;
            (1..=60)
                .find(|_| {
                    bot.team_input(seat, &lineup, &world, CpuLevel::Hard)
                        .weapon
                        .trigger_pressed
                })
                .unwrap()
        };
        for (seat, target) in [(0, 1), (0, 3), (2, 1), (2, 3)] {
            assert_eq!(
                first_shot(seat, target, 0),
                first_shot(seat ^ 1, target ^ 1, 0)
            );
        }
        assert_ne!(first_shot(0, 1, 100), first_shot(2, 1, 108));
        for target in [1, 3] {
            let mut starts = (0..=18).map(|tick| first_shot(0, target, tick));
            let teammate_starts = (0..=18)
                .map(|tick| first_shot(2, target, tick))
                .collect::<Vec<_>>();
            assert!(starts.all(|tick| !teammate_starts.contains(&tick)));
        }
    }

    #[test]
    fn cpu_team_reaction_is_bounded_and_reproducible() {
        let (pilot, players, world) = training();
        let fire_time = |level| {
            let mut bot = pilot.clone();
            (1..=160)
                .find(|_| {
                    bot.team_input(1, &players, &world, level)
                        .weapon
                        .trigger_pressed
                })
                .unwrap()
        };
        for (level, minimum) in [
            (CpuLevel::Easy, 120),
            (CpuLevel::Normal, 80),
            (CpuLevel::Hard, 42),
        ] {
            let first = fire_time(level);
            assert!((minimum..=minimum + 18).contains(&first));
            assert_eq!(first, fire_time(level));
        }
    }
}
