//! 2人分の移動とアクションを別々に集計する。
use super::voices::{Priority, play};
use crate::{
    duel::{DuelCue, Opponent},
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
    reloading: bool,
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
        if self.distance < 2.1 {
            return None;
        }
        self.distance %= 2.1;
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
    (weapon, player): (Res<Weapon>, Single<&SimState>),
    mut motion: Local<[Motion; 2]>,
) {
    if round.screen != Screen::Playing {
        shots.clear();
        hits.clear();
        duel.clear();
        if round.screen != Screen::Pause {
            *motion = default();
        }
        return;
    }

    // 同じフレームで進んだ複数の刻みを、各プレイヤーごとにまとめる。
    let mut fired = [shots.read().last().is_some(), false];
    let mut empty = [false; 2];
    let mut hit = hits.read().map(|hit| hit.destroyed).max();
    for cue in duel.read() {
        for i in 0..2 {
            fired[i] |= cue.fired[i];
            empty[i] |= cue.dry_fire[i];
        }
        if cue.hit.contains(&true) {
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
        let (body, reloading, alive, source) = if let Some(session) = round.duel() {
            let fighter = &session.game.fighters()[index];
            let spatial = index == 1 && session.opponent != Opponent::Local;
            (
                &fighter.body,
                fighter.weapon.reload_remaining.is_some(),
                fighter.alive(),
                spatial.then_some(fighter.eye()),
            )
        } else if index == 0 {
            (
                &player.current,
                weapon.state.reload_remaining.is_some(),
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
            emit("desktop/pulse.ogg", 0.5, 1., Priority::Action);
        } else if empty[index] {
            emit("desktop/click.ogg", 0.32, 0.68, Priority::Action);
        }
        if !alive {
            *state = Motion::default();
            continue;
        }
        if reloading && !state.reloading {
            emit("desktop/reload.ogg", 0.35, 1., Priority::Action);
        }
        state.reloading = reloading;
        match state.step(body) {
            Some(Footfall::Landing) => emit("desktop/step.ogg", 0.54, 0.67, Priority::Movement),
            Some(Footfall::Step) => {
                let speed = if body.position.y > 0.05 { 1.25 } else { 1. };
                emit("desktop/step.ogg", 0.36, speed, Priority::Movement);
            }
            None => {}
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
                    fired: [true, true],
                    dry_fire: [false; 2],
                    hit: [false; 2],
                    defeated: [false; 2],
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
