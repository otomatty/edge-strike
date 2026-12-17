//! ローカル・通信の1対1を入力、画面、音に接続する。
mod avatar;
mod controls;
mod damage;
mod history;
mod online;
mod route;
mod view;

use crate::{
    input::{CursorGrab, LookAngles, PlayerIntent},
    map::DuelCollision,
    player::{MoveTuningRes, Player, SimState, SimTick, ViewKick},
    round::{Round, Screen},
    settings::Settings,
    weapon::{Weapon, WeaponInput},
};
use bevy::prelude::*;
use edge_shared::{
    duel::{Arena, Duel, Events, Input, Outcome, TICKS_PER_SECOND},
    movement::{MoveInput, PlayerState},
};

pub(crate) use controls::{SecondInput, collect_second};
pub use online::{LinkStats, Room, Status};
pub(crate) use view::{DuelViewPlugin, ReadyFrames};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opponent {
    Cpu,
    Local,
    Online,
}

#[derive(Message, Clone, Copy)]
pub(crate) struct DuelCue {
    pub fired: [bool; 2],
    pub dry_fire: [bool; 2],
    pub hit: [bool; 2],
    pub defeated: [bool; 2],
}

impl From<Events> for DuelCue {
    fn from(events: Events) -> Self {
        Self {
            fired: events.shots.map(|shot| shot.is_some()),
            dry_fire: events.dry_fire,
            hit: events.hits.map(|hit| hit.is_some()),
            defeated: events.defeated,
        }
    }
}

const HIT_TICKS: u32 = 12;

pub struct DuelSession {
    pub arena: Arena,
    pub game: Duel,
    pub opponent: Opponent,
    previous: [PlayerState; 2],
    ai: controls::Pilot,
    online: Option<online::Online>,
    pub feedback: &'static str,
    feedback_ticks: u32,
    history: history::History,
    damage: [damage::Damage; 2],
    pub hit_ticks: [u32; 2],
    pub firing_ticks: [u32; 2],
}

impl DuelSession {
    pub(crate) fn new(
        opponent: Opponent,
        arena: Arena,
        room: Option<&Room>,
        collision: &DuelCollision,
        tuning: &MoveTuningRes,
    ) -> Self {
        let game = Duel::new(arena.site().spawns, &collision.0, &tuning.0);
        Self {
            previous: std::array::from_fn(|index| game.fighters()[index].body),
            game,
            arena,
            opponent,
            ai: controls::Pilot::new(opponent, arena, &collision.0, &tuning.0),
            online: room.map(|room| online::Online::connect(room, arena)),
            feedback: "",
            feedback_ticks: 0,
            history: default(),
            damage: default(),
            hit_ticks: [0; 2],
            firing_ticks: [0; 2],
        }
    }

    pub fn network(&self) -> Option<(&Room, Status)> {
        self.online.as_ref().map(|net| (&net.room, net.status))
    }

    pub fn network_status(&self) -> Option<Status> {
        self.network().map(|(_, status)| status)
    }

    pub fn link_stats(&self) -> Option<LinkStats> {
        self.online.as_ref()?.stats
    }

    pub fn recent_scores(&self) -> &str {
        self.history.text()
    }

    pub(crate) fn damage_bearing(&self, seat: usize, yaw: f32) -> Option<(Rot2, f32)> {
        self.damage.get(seat)?.view(yaw)
    }

    pub fn outcome(&self) -> &'static str {
        match self.network_status() {
            Some(Status::Unavailable) => return "NO LINK",
            Some(Status::Interrupted) => return "LINK LOST",
            Some(Status::Abandoned) => return "MATCH ENDED",
            _ => {}
        }
        match (self.opponent, self.game.outcome()) {
            (_, Some(Outcome::Draw)) => "DRAW",
            (Opponent::Cpu | Opponent::Online, Some(Outcome::First)) => "VICTORY",
            (Opponent::Cpu | Opponent::Online, Some(Outcome::Second)) => "DEFEAT",
            (Opponent::Local, Some(Outcome::First)) => "P1 WINS",
            (Opponent::Local, Some(Outcome::Second)) => "P2 WINS",
            (_, None) => "",
        }
    }

    fn present_events(
        &mut self,
        cue: DuelCue,
        reset: [bool; 2],
        cues: &mut MessageWriter<DuelCue>,
    ) {
        self.feedback_ticks = self.feedback_ticks.saturating_sub(1);
        if self.feedback_ticks == 0 {
            self.feedback = "";
        }
        for (i, reset_view) in reset.into_iter().enumerate() {
            let players = self.game.fighters();
            self.damage[i].step(
                players[i].eye(),
                cue.hit[1 - i].then(|| players[1 - i].eye()),
                reset_view,
            );
            self.hit_ticks[i] = if cue.hit[1 - i] {
                HIT_TICKS
            } else {
                self.hit_ticks[i].saturating_sub(1)
            };
            self.firing_ticks[i] = if cue.fired[i] {
                5
            } else {
                self.firing_ticks[i].saturating_sub(1)
            };
            if reset_view {
                self.previous[i] = self.game.fighters()[i].body;
            }
        }
        self.history.record(
            self.opponent,
            self.game.seconds(),
            self.game.fighters().each_ref().map(|fighter| fighter.score),
            self.game
                .fighters()
                .each_ref()
                .map(|fighter| fighter.loadout),
        );
        if cue.defeated.contains(&true) {
            self.feedback_ticks = 2 * TICKS_PER_SECOND;
            self.feedback = match (self.opponent, cue.defeated) {
                (_, [true, true]) => "TRADE   +1 EACH",
                (Opponent::Cpu | Opponent::Online, [false, true]) => "YOU   +1",
                (Opponent::Cpu, _) => "CPU   +1",
                (Opponent::Online, _) => "RIVAL   +1",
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
    (mut tick, mut grab, loadout): (
        ResMut<SimTick>,
        ResMut<CursorGrab>,
        Res<crate::weapon::Loadout>,
    ),
    (world, tuning, frames, settings): (
        Res<DuelCollision>,
        Res<MoveTuningRes>,
        Option<Res<view::ReadyFrames>>,
        Res<Settings>,
    ),
    mut cues: MessageWriter<DuelCue>,
) {
    let Some(session) = round.duel_mut() else {
        return;
    };
    let [one, two] = session.game.fighters();
    session.previous = [one.body, two.body];
    let input = Input {
        loadout: loadout.0[0],
        movement: MoveInput {
            forward: first.forward,
            right: first.right,
            sprint: first.sprint,
            crouch: first.crouch,
            prone: first.prone,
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
    let (cue, reset) = if let Some(remote) = &mut session.online {
        let ready = frames.as_deref().is_none_or(view::ReadyFrames::ready);
        let Some(view) = remote.tick(input, &world.0, &tuning.0, ready) else {
            if remote.status.failed() {
                round.screen = Screen::Results;
                grab.0 = false;
            }
            return;
        };
        session.game = view.game;
        (view.cue, view.reset)
    } else {
        let mut rival = match session.opponent {
            Opponent::Cpu => session.ai.input(two, one, &world.0, settings.cpu_level),
            Opponent::Local => second.consume(two),
            Opponent::Online => return,
        };
        rival.loadout = loadout.0[1];
        let events = session.game.tick([input, rival], &world.0, &tuning.0);
        (DuelCue::from(events), events.respawned)
    };
    session.present_events(cue, reset, &mut cues);
    let [one, _] = session.game.fighters();
    player.previous = session.previous[0];
    player.current = one.body;
    **kick = one.recoil;
    weapon.spec = one.loadout.spec();
    weapon.state.clone_from(&one.weapon);
    if reset[0] || !one.alive() {
        *look = LookAngles {
            yaw: one.yaw,
            pitch: one.pitch,
        };
        *first = default();
    }
    tick.0 += 1;
    if session.game.outcome().is_some() || session.network_status().is_some_and(Status::failed) {
        round.screen = Screen::Results;
        grab.0 = false;
    }
}
