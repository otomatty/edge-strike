//! 通信対戦の表示。自分の移動だけを予測し、体力と得点は常にサーバーの値を使う。
mod health;
mod network;
pub use health::LinkStats;

use super::DuelCue;
use bevy::prelude::Resource;
use edge_realtime::Endpoint;
use edge_shared::{
    duel::{Arena, Duel, Input, TICKS_PER_SECOND, relative_seat},
    movement::{self, CollisionWorld, MoveInput, MoveTuning, PlayerState},
    protocol::duel::{Command, Cues, Phase, State},
};
use network::{Network, Update};
use std::{collections::VecDeque, str::FromStr};

#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct Room {
    name: String,
    relay: Endpoint,
    teams: bool,
}

impl Room {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn with_relay(mut self, relay: Endpoint) -> Self {
        self.relay = relay;
        self
    }

    pub fn with_teams(mut self, teams: bool) -> Self {
        self.teams = teams;
        self
    }

    pub fn teams(&self) -> bool {
        self.teams
    }

    pub fn relay(&self) -> &Endpoint {
        &self.relay
    }

    fn url(&self, arena: Arena) -> String {
        format!(
            "{}/room/{}/ws?map={}&tick_hz=60&timer=timeout",
            self.relay.as_str(),
            self.name,
            if self.teams {
                arena.squad_key()
            } else {
                arena.room_key()
            }
        )
    }
}

impl FromStr for Room {
    type Err = &'static str;
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        if (1..=64).contains(&name.len())
            && name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            Ok(Self {
                name: name.to_owned(),
                relay: Endpoint::default(),
                teams: false,
            })
        } else {
            Err("部屋名は英数字、ハイフン、下線で1〜64文字を指定してください")
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    #[default]
    Connecting,
    Preparing,
    Waiting,
    Playing,
    Unavailable,
    Interrupted,
    Abandoned,
    Finished,
}

impl Status {
    pub fn failed(self) -> bool {
        matches!(
            self,
            Self::Unavailable | Self::Interrupted | Self::Abandoned
        )
    }
}

// サーバーが古い操作を止める200msと同じ範囲だけ先を予測する。
const AHEAD: usize = TICKS_PER_SECOND as usize / 5;

#[derive(Default)]
struct Prediction {
    pending: VecDeque<(u32, MoveInput)>,
    cached: Option<(u32, PlayerState, usize)>,
}

impl Prediction {
    /// 同一の配信を何度読んでも最初から計算し直さない。新しい配信で
    /// サーバーが確定した位置と処理済みの入力に必ず戻す。
    fn predict(
        &mut self,
        tick: u32,
        ack: u32,
        body: PlayerState,
        world: &CollisionWorld,
        tuning: &MoveTuning,
    ) -> PlayerState {
        if let Some((last, predicted, ahead)) = &mut self.cached
            && *last == tick
        {
            if *ahead < AHEAD
                && let Some((_, motion)) = self.pending.back()
            {
                *predicted = movement::step(
                    predicted,
                    motion,
                    1. / TICKS_PER_SECOND as f32,
                    world,
                    tuning,
                );
                *ahead += 1;
            }
            return *predicted;
        }
        let predicted = self.reconcile(ack, body, world, tuning);
        self.cached = Some((tick, predicted, self.pending.len().min(AHEAD)));
        predicted
    }

    fn reset(&mut self) {
        self.pending.clear();
        self.cached = None;
    }
    fn reconcile(
        &mut self,
        ack: u32,
        mut body: PlayerState,
        world: &CollisionWorld,
        tuning: &MoveTuning,
    ) -> PlayerState {
        while self.pending.front().is_some_and(|(seq, _)| *seq <= ack) {
            self.pending.pop_front();
        }
        for (_, motion) in self
            .pending
            .iter()
            .skip(self.pending.len().saturating_sub(AHEAD))
        {
            body = movement::step(&body, motion, 1.0 / TICKS_PER_SECOND as f32, world, tuning);
        }
        body
    }

    fn push(&mut self, seq: u32, input: MoveInput) {
        // 切断検出を待つ間も、再計算するのは直近の入力だけにする。
        if self.pending.len() == TICKS_PER_SECOND as usize {
            self.pending.pop_front();
        }
        self.pending.push_back((seq, input));
    }
}

pub(super) struct Online {
    network: Network,
    pub status: Status,
    pub room: Room,
    pub stats: Option<LinkStats>,
    pub joined: u32,
    replica: Replica,
}

#[derive(Default)]
struct Replica {
    command: Command,
    prediction: Prediction,
    cues: [Cues; 4],
}

pub(super) struct Presentation {
    pub game: Duel,
    pub cue: DuelCue,
    pub reset: [bool; 4],
}

impl Online {
    pub fn connect(room: &Room, arena: Arena) -> Self {
        Self {
            network: Network::connect(room, arena),
            room: room.clone(),
            status: Status::Connecting,
            stats: None,
            joined: 0,
            replica: Replica::default(),
        }
    }

    pub fn tick(
        &mut self,
        input: Input,
        world: &CollisionWorld,
        tuning: &MoveTuning,
        ready: bool,
    ) -> Option<Presentation> {
        let (seat, frame) = match self.network.latest() {
            Update::Connecting => return None,
            Update::Disconnected => {
                self.status = if self.status == Status::Connecting {
                    Status::Unavailable
                } else {
                    Status::Interrupted
                };
                return None;
            }
            Update::Frame(seat, state, stats) => {
                self.stats = Some(stats.current(tokio::time::Instant::now()));
                (seat, state)
            }
        };
        self.joined = frame.joined.count_ones();
        if !ready && frame.phase == Phase::Waiting {
            self.status = Status::Preparing;
            return None;
        }
        self.status = match frame.phase {
            Phase::Waiting => Status::Waiting,
            Phase::Abandoned => Status::Abandoned,
            Phase::Playing if frame.game.outcome().is_some() => Status::Finished,
            Phase::Playing => Status::Playing,
        };
        let view = self.replica.apply(&frame, seat, input, world, tuning);
        if matches!(self.status, Status::Playing | Status::Waiting) {
            self.network.send(self.replica.command);
        }
        Some(view)
    }
}

impl Replica {
    fn apply(
        &mut self,
        state: &State,
        seat: usize,
        mut input: Input,
        world: &CollisionWorld,
        tuning: &MoveTuning,
    ) -> Presentation {
        let next = std::array::from_fn(|i| state.cues[relative_seat(seat, i)]);
        let before = self.cues;
        self.cues = next;
        let cue = DuelCue {
            fired: std::array::from_fn(|i| before[i].fired != next[i].fired),
            dry_fire: std::array::from_fn(|i| before[i].dry_fire != next[i].dry_fire),
            hit: std::array::from_fn(|i| before[i].hit != next[i].hit),
            defeated: std::array::from_fn(|i| before[i].defeated != next[i].defeated),
            attacker: std::array::from_fn(|i| {
                if state.game.is_squad() {
                    (before[i].wounded != next[i].wounded)
                        .then(|| next[i].attacker.map(|source| relative_seat(seat, source)))
                        .flatten()
                } else {
                    // 1対1の従来の配信では射手の命中数だけで相手を特定できる。
                    let other = i ^ 1;
                    (before[other].hit != next[other].hit).then_some(other)
                }
            }),
            killer: std::array::from_fn(|i| {
                (before[i].defeated != next[i].defeated)
                    .then(|| next[i].killer.map(|source| relative_seat(seat, source)))
                    .flatten()
            }),
        };
        let reset = std::array::from_fn(|i| {
            self.command.seq == 0 || before[i].respawned != next[i].respawned
        });
        let me = &state.game.fighters()[seat];
        let playing = state.phase == Phase::Playing && state.game.outcome().is_none();
        let mut predicted = me.body;
        if reset[0] || !me.alive() || !playing {
            self.prediction.reset();
            input = Input {
                loadout: input.loadout,
                ..Input::default()
            };
            input.movement.yaw = me.yaw;
            input.movement.pitch = me.pitch;
        }
        self.command.sample(input);
        if playing && me.alive() && !reset[0] {
            self.prediction.push(self.command.seq, input.movement);
            predicted =
                self.prediction
                    .predict(state.tick, state.ack[seat], me.body, world, tuning);
        }
        Presentation {
            game: state.view(seat, predicted),
            cue,
            reset,
        }
    }
}

#[cfg(test)]
mod tests;
