//! 2人分の移動とアクションを別々に集計する。
use super::{
    arsenal::{EMPTY, LAND, Reload, Sounds},
    ground::Ground,
    voices::{Priority, play},
};
use crate::{
    duel::{DuelCue, Opponent},
    map::MapDef,
    player::SimState,
    round::{Round, Screen},
    target::TargetHit,
    weapon::{ShotFired, Weapon},
};
use bevy::prelude::*;
use edge_shared::movement::PlayerState;

#[derive(Default)]
pub(super) struct Motion {
    previous: Option<Vec3>,
    distance: f32,
    falling: bool,
    reload: Reload,
    steps: u8,
}

#[derive(PartialEq, Debug)]
enum Footfall {
    Step,
    Landing,
}

impl Motion {
    fn step(&mut self, body: &PlayerState) -> Option<Footfall> {
        let previous = self.previous.replace(body.position);
        let landing = self.falling && body.on_ground;
        if !body.on_ground {
            self.falling |= body.velocity.y < -1.;
            self.distance = 0.;
            return None;
        }
        self.falling = false;
        if landing {
            return Some(Footfall::Landing);
        }
        self.distance += previous?.xz().distance(body.position.xz());
        let stride = if body.prone {
            0.73
        } else if body.crouching {
            1.15
        } else {
            1.85
        };
        if self.distance < stride {
            return None;
        }
        self.distance %= stride;
        self.steps = self.steps.wrapping_add(1);
        Some(Footfall::Step)
    }
}

pub(super) fn effects(
    mut commands: Commands,
    assets: Res<AssetServer>,
    round: Res<Round>,
    (mut shots, mut hits, mut duel): (
        MessageReader<ShotFired>,
        MessageReader<TargetHit>,
        MessageReader<DuelCue>,
    ),
    (weapon, player, map): (Res<Weapon>, Single<&SimState>, Res<MapDef>),
    mut motion: Local<[Motion; 4]>,
) {
    // 最後の一発で結果や交代画面になったときも、そのフレームの発射・得点音を残す。
    let end = matches!(round.screen, Screen::Results | Screen::Handoff);
    if round.screen != Screen::Playing && !end {
        shots.clear();
        hits.clear();
        duel.clear();
        if round.screen != Screen::Pause {
            *motion = default();
        }
        return;
    }

    // 同じフレームで進んだ複数の刻みを、各プレイヤーごとにまとめる。
    let mut fired = [shots.read().last().is_some(), false, false, false];
    let mut empty = [false; 4];
    let mut hit = hits.read().map(|hit| hit.destroyed).max();
    for cue in duel.read() {
        for i in 0..4 {
            fired[i] |= cue.fired[i];
            empty[i] |= cue.dry_fire[i];
        }
        if round.duel().is_some_and(|s| s.game.is_squad()) {
            if cue.hit[0] {
                hit = Some(hit.unwrap_or(false) || cue.killer.contains(&Some(0)));
            }
        } else if cue.hit.contains(&true) {
            hit = Some(hit.unwrap_or(false) || cue.defeated.contains(&true));
        }
    }
    if let Some(destroyed) = hit {
        let file = if destroyed {
            "desktop/point.ogg"
        } else {
            "desktop/hit.ogg"
        };
        play(
            &mut commands,
            &assets,
            file,
            0.55,
            1.,
            Priority::Feedback,
            None,
        );
    }

    for (index, state) in motion.iter_mut().enumerate() {
        // 分割画面では1P・2Pとも同じ条件で再生する。1画面の対戦では相手の音に位置を付ける。
        let (body, kind, remaining, alive, source) = if let Some(session) = round.duel() {
            let Some(fighter) = session.game.fighters().get(index) else {
                *state = default();
                continue;
            };
            let spatial = index > 0 && session.opponent != Opponent::Local;
            (
                &fighter.body,
                fighter.loadout,
                fighter.weapon.reload_remaining,
                fighter.alive(),
                spatial.then_some(fighter.eye()),
            )
        } else if index == 0 {
            (
                &player.current,
                weapon.spec.kind,
                weapon.state.reload_remaining,
                true,
                None,
            )
        } else {
            break;
        };
        let mut emit = |file, gain, speed, priority| {
            play(&mut commands, &assets, file, gain, speed, priority, source);
        };
        if fired[index] {
            emit(Sounds::for_kind(kind).shot, 0.48, 1., Priority::Action);
        } else if empty[index] {
            emit(EMPTY, 0.31, 1., Priority::Action);
        }
        if end || !alive {
            *state = Motion::default();
            continue;
        }
        if let Some((file, speed)) = state.reload.advance(kind, remaining) {
            emit(file, 0.35, speed, Priority::Action);
        }
        if let Some(foot) = state.step(body) {
            let ground = Ground::at(body.position, round.duel().map(|s| s.arena), &map);
            let (gain, speed) = if foot == Footfall::Landing {
                emit(LAND, 0.33, 1., Priority::Movement);
                (0.4, 0.86)
            } else if body.prone {
                (0.11, 0.72)
            } else if body.crouching {
                (0.15, 0.89)
            } else if body.velocity.xz().length()
                > edge_shared::movement::MoveTuning::DEFAULT.walk_speed + 0.1
            {
                (0.36, 1.06)
            } else {
                (0.26, 1.)
            };
            let variation = [1., 0.96, 1.017, 0.98][state.steps as usize % 4];
            emit(ground.file(), gain, speed * variation, Priority::Movement);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_actions_play_and_only_a_cpu_uses_world_coordinates() {
        use crate::{
            HeadlessClientPlugins,
            round::{RoundPlugin, Start},
        };
        use bevy::{asset::AssetPlugin, input::InputPlugin, time::TimeUpdateStrategy};
        for opponent in [Opponent::Local, Opponent::Cpu] {
            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                AssetPlugin::default(),
                InputPlugin,
                HeadlessClientPlugins,
                RoundPlugin,
            ))
            .init_asset::<AudioSource>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(default()))
            .add_systems(PostUpdate, effects);
            app.update();
            app.world_mut().write_message(Start::Duel(opponent));
            app.update();
            let eye = app
                .world()
                .resource::<Round>()
                .duel()
                .unwrap()
                .game
                .fighters()[1]
                .eye();
            for _ in 0..2 {
                app.world_mut().write_message(DuelCue {
                    fired: [true, true, false, false],
                    ..default()
                });
            }
            app.update();
            let world = app.world_mut();
            let mut query = world.query::<(&PlaybackSettings, Option<&Transform>)>();
            let effects: Vec<_> = query.iter(world).collect();
            assert_eq!(effects.len(), 2);
            let positions: Vec<_> = effects
                .iter()
                .filter(|(s, _)| s.spatial)
                .map(|(_, t)| t.unwrap().translation)
                .collect();
            if opponent == Opponent::Cpu {
                assert_eq!(positions, vec![eye]);
            } else {
                assert!(positions.is_empty());
            }
        }
    }

    #[test]
    fn last_round_in_practice_plays_even_on_the_result_frame() {
        use crate::{
            HeadlessClientPlugins,
            round::{RoundPlugin, Start},
        };
        use bevy::{asset::AssetPlugin, input::InputPlugin, time::TimeUpdateStrategy};
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            InputPlugin,
            HeadlessClientPlugins,
            RoundPlugin,
        ))
        .init_asset::<AudioSource>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(default()))
        .add_systems(PostUpdate, effects);
        app.update();
        app.world_mut().write_message(Start::Solo);
        app.update();
        let w = app.world_mut();
        let mut weapon = w.resource_mut::<Weapon>();
        weapon.state.magazine = 1;
        weapon.state.reserve = 0;
        let dt = w.resource::<Time<Fixed>>().timestep();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(dt));
        app.update();
        app.world_mut()
            .write_message(bevy::input::mouse::MouseButtonInput {
                button: MouseButton::Left,
                state: bevy::input::ButtonState::Pressed,
                window: Entity::PLACEHOLDER,
            });
        for _ in 0..3 {
            app.update();
        }
        let w = app.world_mut();
        assert_eq!(w.resource::<Round>().screen, Screen::Results);
        let shots = w
            .query::<&AudioPlayer>()
            .iter(w)
            .filter(|s| s.0.path().unwrap().path() == std::path::Path::new("desktop/kite_shot.ogg"))
            .count();
        assert_eq!(shots, 1);
    }

    #[test]
    fn walking_and_landing_cues_are_independent_and_air_time_adds_no_distance() {
        let mut state = Motion::default();
        let mut player = PlayerState {
            on_ground: true,
            ..default()
        };
        assert_eq!(state.step(&player), None);
        player.position.x = 2.2;
        assert_eq!(state.step(&player), Some(Footfall::Step));
        assert_eq!(state.step(&player), None);
        player.on_ground = false;
        player.position.x = 8.;
        player.velocity.y = -3.;
        assert_eq!(state.step(&player), None);
        player.on_ground = true;
        player.position.x = 10.;
        assert_eq!(state.step(&player), Some(Footfall::Landing));
        assert_eq!(state.step(&player), None);
    }
}
