//! オフラインの1対1を入力、画面、音に接続する。
mod controls;
mod view;

use crate::{
    input::{CursorGrab, LookAngles, PlayerIntent},
    map::{MapCollision, SpawnPoint},
    player::{MoveTuningRes, Player, SimState, SimTick, ViewKick},
    round::{Round, Screen},
    weapon::{Weapon, WeaponInput},
};
use bevy::prelude::*;
use edge_shared::{
    duel::{Duel, Events, Input, Outcome, Spawn, TICKS_PER_SECOND},
    movement::{MoveInput, PlayerState},
};

pub(crate) use controls::{SecondInput, collect_second};
pub(crate) use view::DuelViewPlugin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opponent {
    Cpu,
    Local,
}

#[derive(Message, Clone, Copy)]
pub(crate) struct DuelCue {
    pub fired: [bool; 2],
    pub dry_fire: [bool; 2],
    pub hit: [bool; 2],
    pub defeated: [bool; 2],
}

pub struct DuelSession {
    pub game: Duel,
    pub opponent: Opponent,
    previous: [PlayerState; 2],
    ai: controls::Pilot,
    pub feedback: &'static str,
    feedback_ticks: u32,
    pub hit_ticks: [u32; 2],
    pub firing_ticks: [u32; 2],
}

impl DuelSession {
    pub(crate) fn new(
        opponent: Opponent,
        spawn: &SpawnPoint,
        collision: &MapCollision,
        tuning: &MoveTuningRes,
    ) -> Self {
        let spawns = [
            Spawn {
                position: spawn.position,
                yaw: spawn.yaw,
            },
            Spawn {
                position: spawn.position + Quat::from_rotation_y(spawn.yaw) * Vec3::NEG_Z * 12.,
                yaw: spawn.yaw + std::f32::consts::PI,
            },
        ];
        let game = Duel::new(spawns, &collision.0, &tuning.0);
        Self {
            previous: std::array::from_fn(|index| game.fighters()[index].body),
            game,
            opponent,
            ai: default(),
            feedback: "",
            feedback_ticks: 0,
            hit_ticks: [0; 2],
            firing_ticks: [0; 2],
        }
    }

    pub fn outcome(&self) -> &'static str {
        match (self.opponent, self.game.outcome()) {
            (_, Some(Outcome::Draw)) => "DRAW",
            (Opponent::Cpu, Some(Outcome::First)) => "VICTORY",
            (Opponent::Cpu, Some(Outcome::Second)) => "DEFEAT",
            (Opponent::Local, Some(Outcome::First)) => "P1 WINS",
            (Opponent::Local, Some(Outcome::Second)) => "P2 WINS",
            (_, None) => "",
        }
    }

    fn present_events(&mut self, events: &Events, cues: &mut MessageWriter<DuelCue>) {
        let cue = DuelCue {
            fired: events.shots.map(|shot| shot.is_some()),
            dry_fire: events.dry_fire,
            hit: events.hits.map(|hit| hit.is_some()),
            defeated: events.defeated,
        };
        self.feedback_ticks = self.feedback_ticks.saturating_sub(1);
        if self.feedback_ticks == 0 {
            self.feedback = "";
        }
        for i in 0..2 {
            self.hit_ticks[i] = if cue.hit[1 - i] {
                12
            } else {
                self.hit_ticks[i].saturating_sub(1)
            };
            self.firing_ticks[i] = if cue.fired[i] {
                5
            } else {
                self.firing_ticks[i].saturating_sub(1)
            };
            if events.respawned[i] {
                self.previous[i] = self.game.fighters()[i].body;
            }
        }
        if cue.defeated.contains(&true) {
            self.feedback_ticks = 2 * TICKS_PER_SECOND;
            self.feedback = match (self.opponent, cue.defeated) {
                (_, [true, true]) => "TRADE   +1 EACH",
                (Opponent::Cpu, [false, true]) => "YOU   +1",
                (Opponent::Cpu, _) => "CPU   +1",
                (Opponent::Local, [false, true]) => "P1   +1",
                (Opponent::Local, _) => "P2   +1",
            };
        }
        if cue.fired.contains(&true) || cue.dry_fire.contains(&true) {
            cues.write(cue);
        }
    }
}

pub(crate) fn advance_duel(
    mut round: ResMut<Round>,
    mut player: Single<&mut SimState, With<Player>>,
    (mut first, mut second): (ResMut<PlayerIntent>, ResMut<SecondInput>),
    (mut look, mut kick, mut weapon): (ResMut<LookAngles>, ResMut<ViewKick>, ResMut<Weapon>),
    (mut tick, mut grab): (ResMut<SimTick>, ResMut<CursorGrab>),
    (world, tuning): (Res<MapCollision>, Res<MoveTuningRes>),
    mut cues: MessageWriter<DuelCue>,
) {
    let Some(session) = round.duel_mut() else {
        return;
    };
    let [one, two] = session.game.fighters();
    session.previous = [one.body, two.body];
    let input = Input {
        movement: MoveInput {
            forward: first.forward,
            right: first.right,
            sprint: first.sprint,
            crouch: first.crouch,
            jump: std::mem::take(&mut first.jump_pressed),
            yaw: look.yaw,
            pitch: look.pitch,
        },
        weapon: WeaponInput {
            trigger_held: first.fire_held,
            trigger_pressed: first.fire_pressed,
            reload_pressed: first.reload_pressed,
        },
    };
    let rival = match session.opponent {
        Opponent::Cpu => session.ai.input(two, one, &world.0),
        Opponent::Local => second.consume(two),
    };
    let events = session.game.tick([input, rival], &world.0, &tuning.0);
    session.present_events(&events, &mut cues);
    let [one, _] = session.game.fighters();
    player.previous = session.previous[0];
    player.current = one.body;
    **kick = one.recoil;
    weapon.state.clone_from(&one.weapon);
    if events.respawned[0] || !one.alive() {
        *look = LookAngles {
            yaw: one.yaw,
            pitch: one.pitch,
        };
        *first = default();
    }
    tick.0 += 1;
    if session.game.outcome().is_some() {
        round.screen = Screen::Results;
        grab.0 = false;
    }
}
