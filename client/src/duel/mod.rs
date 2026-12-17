//! ローカル・通信の対戦を入力、画面、音に接続する。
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
    CpuTeam,
    Local,
    Online,
}

#[derive(Message, Clone, Copy, Default)]
pub(crate) struct DuelCue {
    pub fired: [bool; 4],
    pub dry_fire: [bool; 4],
    pub hit: [bool; 4],
    pub defeated: [bool; 4],
    pub attacker: [Option<usize>; 4],
    pub killer: [Option<usize>; 4],
}

impl<const N: usize> From<Events<N>> for DuelCue {
    fn from(events: Events<N>) -> Self {
        let mut cue = Self::default();
        for i in 0..N {
            cue.fired[i] = events.shots[i].is_some();
            cue.dry_fire[i] = events.dry_fire[i];
            cue.hit[i] = events.hits[i].is_some();
            cue.defeated[i] = events.defeated[i];
            cue.attacker[i] = events.attacker[i];
            if events.defeated[i] {
                cue.killer[i] = events.attacker[i];
            }
        }
        cue
    }
}

const HIT_TICKS: u32 = 12;

pub struct DuelSession {
    pub arena: Arena,
    pub game: Duel,
    pub opponent: Opponent,
    previous: [PlayerState; 4],
    ai: Vec<controls::Pilot>,
    online: Option<online::Online>,
    pub feedback: &'static str,
    feedback_ticks: u32,
    history: history::History,
    damage: [damage::Damage; 2],
    pub hit_ticks: [u32; 4],
    pub marker_ticks: [u32; 4],
    pub firing_ticks: [u32; 4],
}

impl DuelSession {
    pub(crate) fn new(
        opponent: Opponent,
        arena: Arena,
        room: Option<&Room>,
        collision: &DuelCollision,
        tuning: &MoveTuningRes,
    ) -> Self {
        let game = if opponent == Opponent::CpuTeam || room.is_some_and(Room::teams) {
            Duel::squad(arena, &collision.0, &tuning.0)
        } else {
            Duel::new(arena.site().spawns, &collision.0, &tuning.0)
        };
        Self {
            previous: std::array::from_fn(|index| {
                game.fighters()
                    .get(index)
                    .map(|f| f.body)
                    .unwrap_or_default()
            }),
            game,
            arena,
            opponent,
            ai: controls::Pilot::group(opponent, arena, &collision.0, &tuning.0),
            online: room.map(|room| online::Online::connect(room, arena)),
            feedback: "",
            feedback_ticks: 0,
            history: default(),
            damage: default(),
            hit_ticks: [0; 4],
            marker_ticks: [0; 4],
            firing_ticks: [0; 4],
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

    pub fn joined(&self) -> u32 {
        self.online.as_ref().map_or(0, |net| net.joined)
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
            (Opponent::Cpu | Opponent::CpuTeam | Opponent::Online, Some(Outcome::First)) => {
                "VICTORY"
            }
            (Opponent::Cpu | Opponent::CpuTeam | Opponent::Online, Some(Outcome::Second)) => {
                "DEFEAT"
            }
            (Opponent::Local, Some(Outcome::First)) => "P1 WINS",
            (Opponent::Local, Some(Outcome::Second)) => "P2 WINS",
            (_, None) => "",
        }
    }

    fn present_events(
        &mut self,
        cue: DuelCue,
        reset: [bool; 4],
        cues: &mut MessageWriter<DuelCue>,
    ) {
        self.feedback_ticks = self.feedback_ticks.saturating_sub(1);
        if self.feedback_ticks == 0 {
            self.feedback = "";
        }
        let players = self.game.fighters();
        for (i, reset_view) in reset.into_iter().take(players.len()).enumerate() {
            if let Some(damage) = self.damage.get_mut(i) {
                damage.step(
                    players[i].eye(),
                    cue.attacker[i].map(|shooter| players[shooter].eye()),
                    reset_view,
                );
            }
            self.marker_ticks[i] = if cue.hit[i] {
                HIT_TICKS
            } else {
                self.marker_ticks[i].saturating_sub(1)
            };
            self.hit_ticks[i] = if cue.attacker[i].is_some() {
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
        let sides = self.game.sides();
        let scores = sides.each_ref().map(|fighter| fighter.score);
        if self.game.is_squad() {
            self.history
                .teams(self.game.seconds(), scores, players, cue.killer);
        } else {
            self.history.record(
                self.opponent,
                self.game.seconds(),
                scores,
                sides.each_ref().map(|fighter| fighter.loadout),
            );
        }
        if cue.defeated.contains(&true) {
            self.feedback_ticks = 2 * TICKS_PER_SECOND;
            let [a, b, c, d] = cue.defeated;
            self.feedback = if self.game.is_squad() {
                match (a || c, b || d) {
                    (true, true) => "BOTH TEAMS SCORED",
                    (_, true) if cue.killer.contains(&Some(0)) => "YOU SCORED",
                    (_, true) => "ALLY SCORED",
                    _ => "ORANGE SCORED",
                }
            } else {
                match (self.opponent, [a, b]) {
                    (_, [true, true]) => "TRADE   +1 EACH",
                    (Opponent::Cpu | Opponent::CpuTeam | Opponent::Online, [false, true]) => {
                        "YOU   +1"
                    }
                    (Opponent::Cpu | Opponent::CpuTeam, _) => "CPU   +1",
                    (Opponent::Online, _) => "RIVAL   +1",
                    (Opponent::Local, [false, true]) => "P1   +1",
                    (Opponent::Local, _) => "P2   +1",
                }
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
    for (previous, fighter) in session.previous.iter_mut().zip(session.game.fighters()) {
        *previous = fighter.body;
    }
    let [one, two] = session.game.sides();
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
    } else if session.opponent == Opponent::CpuTeam {
        let players = session.game.fighters();
        let inputs = std::array::from_fn::<_, 4, _>(|seat| {
            if seat == 0 {
                return input;
            }
            let mut bot =
                session.ai[seat - 1].team_input(seat, players, &world.0, settings.cpu_level);
            bot.loadout = loadout.0[1];
            bot
        });
        let events = session.game.tick(inputs, &world.0, &tuning.0);
        (DuelCue::from(events), events.respawned)
    } else {
        let mut rival = match session.opponent {
            Opponent::Cpu => session.ai[0].input(two, one, &world.0, settings.cpu_level),
            Opponent::Local => second.consume(two),
            Opponent::CpuTeam | Opponent::Online => return,
        };
        rival.loadout = loadout.0[1];
        let events = session.game.tick([input, rival], &world.0, &tuning.0);
        (
            DuelCue::from(events),
            [events.respawned[0], events.respawned[1], false, false],
        )
    };
    session.present_events(cue, reset, &mut cues);
    let [one, _] = session.game.sides();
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
