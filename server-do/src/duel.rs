//! 1試合の時間と全員の入力を管理する。状態を進めるのは DO のタイマーだけ。
use edge_shared::{
    duel::{Arena, Duel, Input, TICKS_PER_SECOND, TIME_LIMIT},
    movement::{CollisionWorld, MoveTuning},
    protocol::{
        PlayerId,
        duel::{Command, Phase, State},
    },
};

const STOP_INPUT_MS: u64 = 200;
const DISCONNECT_MS: u64 = 5_000;
const WAIT_MS: u64 = 120_000;
const FINAL_MS: u64 = 3_000;

#[derive(Default)]
struct Controller {
    latest: Command,
    applied: Command,
    last_seen: Option<u64>,
    last_input: Option<u64>,
}

impl Controller {
    fn receive(&mut self, command: Command, now: u64) -> bool {
        if command.seq <= self.latest.seq {
            return false;
        }
        self.latest = command;
        self.last_seen = Some(now);
        self.last_input = Some(now);
        true
    }

    fn take(&mut self, now: u64) -> Input {
        let mut input = self.latest.after(&self.applied);
        self.applied = self.latest;
        if self
            .last_input
            .is_none_or(|at| now.saturating_sub(at) >= STOP_INPUT_MS)
        {
            // 通信が止まったときに移動と押しっぱなしだけが延々と続くことを避ける。
            let look = input.movement;
            input = Input {
                loadout: input.loadout,
                ..Input::default()
            };
            input.movement.yaw = look.yaw;
            input.movement.pitch = look.pitch;
        }
        input
    }
}

pub(super) struct Match {
    world: CollisionWorld,
    controls: [Controller; 4],
    state: State,
    created: u64,
    started: Option<u64>,
    steps: u64,
    finished: Option<u64>,
}

impl Match {
    pub(super) fn new(now: u64, arena: Arena, squad: bool) -> Self {
        let site = arena.site();
        let world = site.collision();
        let game = if squad {
            Duel::squad(arena, &world, &MoveTuning::DEFAULT)
        } else {
            Duel::new(site.spawns, &world, &MoveTuning::DEFAULT)
        };
        Self {
            world,
            state: State {
                arena,
                tick: 0,
                phase: Phase::Waiting,
                game,
                ack: [0; 4],
                joined: 0,
                cues: Default::default(),
            },
            controls: Default::default(),
            created: now,
            started: None,
            steps: 0,
            finished: None,
        }
    }

    pub(super) fn waiting(&self) -> bool {
        self.state.phase == Phase::Waiting
    }

    pub(super) fn join(&mut self, id: PlayerId, now: u64) {
        self.state.joined |= 1 << id.0;
        self.controls[usize::from(id.0)] = Controller {
            last_seen: Some(now),
            ..Default::default()
        };
    }

    /// 描画が重い間に通信だけが生きていても、移動や操作を延長しない。
    pub(super) fn ping(&mut self, id: PlayerId, now: u64) {
        self.controls[usize::from(id.0)].last_seen = Some(now);
    }

    pub(super) fn receive(&mut self, id: PlayerId, command: Command, now: u64) -> bool {
        self.finished.is_none() && self.controls[usize::from(id.0)].receive(command, now)
    }

    pub(super) fn leave(&mut self, id: PlayerId, now: u64) {
        let i = usize::from(id.0);
        if self.waiting() {
            self.state.joined &= !(1 << i);
            self.controls[i] = Controller::default();
            self.state.ack[i] = 0;
        } else if self.finished.is_none() {
            self.abandon(now);
        }
    }

    fn step<const N: usize>(&mut self, now: u64) {
        let inputs: [Input; N] = std::array::from_fn(|slot| self.controls[slot].take(now));
        let events = self
            .state
            .game
            .tick(inputs, &self.world, &MoveTuning::DEFAULT);
        for (slot, control) in self.controls[..N].iter().enumerate() {
            self.state.cues[slot].record(&events, slot);
            self.state.ack[slot] = control.applied.seq;
        }
    }

    fn abandon(&mut self, now: u64) {
        self.state.phase = Phase::Abandoned;
        self.finished = Some(now);
    }

    /// 準備中は試合時間を消費しない。終了直後も同じ結果を繰り返し配信する。
    pub(super) fn advance(&mut self, tick: u32, now: u64) -> Option<&State> {
        self.state.tick = tick;
        if let Some(end) = self.finished {
            return (now.saturating_sub(end) < FINAL_MS).then_some(&self.state);
        }
        let timed_out = self.controls.iter().any(|c| {
            c.last_seen
                .is_some_and(|at| now.saturating_sub(at) >= DISCONNECT_MS)
        });
        if timed_out || (self.waiting() && now.saturating_sub(self.created) >= WAIT_MS) {
            self.abandon(now);
            return Some(&self.state);
        }
        if self.waiting() {
            if self.controls[..self.state.game.fighters().len()]
                .iter()
                .any(|c| c.latest.seq == 0)
            {
                // 最初の刻みで全員の押下を適用してから処理済みの連番を返す。
                return Some(&self.state);
            }
            self.state.phase = Phase::Playing;
        }
        let start = self.started.get_or_insert(now);
        // タイマーの丸めと短い遅れを相殺する。長い停止からの復帰時も一度に処理する量を制限。
        let due = (1 + now.saturating_sub(*start) * u64::from(TICKS_PER_SECOND) / 1000)
            .min(u64::from(TIME_LIMIT * TICKS_PER_SECOND));
        for _ in 0..due.saturating_sub(self.steps).min(4) {
            if self.state.game.is_squad() {
                self.step::<4>(now);
            } else {
                self.step::<2>(now);
            }
            self.steps += 1;
            if self.state.game.outcome().is_some() {
                self.finished = Some(now);
                break;
            }
        }
        Some(&self.state)
    }
}

#[cfg(test)]
mod tests;
