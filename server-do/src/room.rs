//! 試合の状態と固定時間刻みのシミュレーション。

use std::{f32::consts::TAU, mem};

use edge_shared::{
    constants::{DEFAULT_TICK_HZ, MAX_PLAYERS, TICK_RATES_HZ},
    hit::{self, Aabb, Ray},
    protocol::{
        InputFrame, PLAYER_STATE_LEN, PlayerId, PlayerState, SNAPSHOT_HEADER_LEN, ServerMessage,
        Snapshot,
    },
};

const MAX_REWIND: usize = 64;
const HISTORY_LEN: usize = MAX_REWIND + 1;
const MAX_RAYS: u16 = 4096;
const ARENA_LIMIT: f32 = 40.0;
const SHOT_RANGE: f32 = 200.0;
const RANDOM_SEED: u32 = 0x1234_5678;
const BLOCKERS: [([f32; 3], [f32; 3]); 4] = [
    ([-2.0, 0.0, -1.0], [2.0, 2.5, 1.0]),
    ([-7.0, 0.0, -5.0], [-5.0, 2.0, -2.0]),
    ([4.0, 0.0, 3.0], [5.0, 3.0, 7.0]),
    ([-4.0, 0.0, 6.0], [-1.0, 2.0, 7.0]),
];

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum TimerMode {
    #[default]
    Interval,
    Timeout,
}

impl TimerMode {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Interval => "interval",
            Self::Timeout => "timeout",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Settings {
    pub tick_hz: u32,
    pub timer: TimerMode,
    pub rays: u16,
    pub rewind: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tick_hz: DEFAULT_TICK_HZ,
            timer: TimerMode::default(),
            rays: 0,
            rewind: 0,
        }
    }
}

impl Settings {
    pub(super) fn valid(self) -> bool {
        TICK_RATES_HZ.contains(&self.tick_hz) && self.rays <= MAX_RAYS && self.rewind <= MAX_REWIND
    }
}

struct PositionHistory {
    positions: [[f32; 3]; HISTORY_LEN],
    next: usize,
    len: usize,
}

impl PositionHistory {
    fn new(spawn: [f32; 3]) -> Self {
        Self {
            positions: [spawn; HISTORY_LEN],
            next: 1,
            len: 1,
        }
    }

    fn push(&mut self, position: [f32; 3]) {
        self.positions[self.next] = position;
        self.next = (self.next + 1) % HISTORY_LEN;
        self.len = (self.len + 1).min(HISTORY_LEN);
    }

    fn at(&self, rewind: usize) -> [f32; 3] {
        let age = rewind.min(self.len - 1);
        self.positions[(self.next + HISTORY_LEN - 1 - age) % HISTORY_LEN]
    }
}

struct Player {
    state: PlayerState,
    history: PositionHistory,
    latest: Option<InputFrame>,
    pending_shot: Option<InputFrame>,
    last_shot_seq: Option<u32>,
}

impl Player {
    fn new(id: PlayerId) -> Self {
        let angle = f32::from(id.0) * TAU / 16.0;
        let (sin, cos) = angle.sin_cos();
        let position = [8.0 * sin, 0.0, 8.0 * cos];
        Self {
            state: PlayerState {
                id,
                position: position.into(),
                yaw: angle,
                pitch: 0.0,
                flags: 0,
            },
            history: PositionHistory::new(position),
            latest: None,
            pending_shot: None,
            last_shot_seq: None,
        }
    }

    fn advance(&mut self, dt: f32) {
        self.state.flags = 0;
        if let Some(frame) = self.latest {
            // 仮の移動。後でレーン C の shared::movement に置き換える。
            let input = frame.input;
            let speed = if input.sprint { 8.0 } else { 5.0 };
            let (sin, cos) = input.yaw.sin_cos();
            let forward = input.forward.clamp(-1.0, 1.0);
            let right = input.right.clamp(-1.0, 1.0);
            let position = &mut self.state.position;
            position.x = (position.x + (right * cos - forward * sin) * speed * dt)
                .clamp(-ARENA_LIMIT, ARENA_LIMIT);
            position.z = (position.z + (-right * sin - forward * cos) * speed * dt)
                .clamp(-ARENA_LIMIT, ARENA_LIMIT);
            self.state.yaw = input.yaw;
            self.state.pitch = input.pitch.clamp(-1.5, 1.5);
        }
        self.history.push(self.state.position.to_array());
    }

    fn shot(&mut self) -> Option<Ray> {
        let frame = self.pending_shot.take()?;
        self.last_shot_seq = Some(frame.seq);
        self.state.flags = 1;
        Some(Ray::from_yaw_pitch(
            hit::eye_position(self.state.position),
            frame.input.yaw,
            frame.input.pitch.clamp(-1.5, 1.5),
        ))
    }
}

pub(super) struct Room {
    players: [Option<Player>; MAX_PLAYERS],
    pub settings: Settings,
    pub tick: u32,
    pub inputs_received: u64,
    pub snapshots_sent: u64,
    rng: u32,
    blockers: [Aabb; 4],
    snapshot: Snapshot,
    encoded: Vec<u8>,
}

impl Default for Room {
    fn default() -> Self {
        Self {
            players: std::array::from_fn(|_| None),
            settings: Settings::default(),
            tick: 0,
            inputs_received: 0,
            snapshots_sent: 0,
            rng: RANDOM_SEED,
            blockers: BLOCKERS.map(|(min, max)| Aabb {
                min: min.into(),
                max: max.into(),
            }),
            snapshot: Snapshot {
                tick: 0,
                server_time_ms: 0,
                ack_input_seq: 0,
                ack_client_time_us: 0,
                hits: 0,
                players: Vec::with_capacity(MAX_PLAYERS),
            },
            encoded: Vec::with_capacity(SNAPSHOT_HEADER_LEN + PLAYER_STATE_LEN * MAX_PLAYERS),
        }
    }
}

pub(super) struct TickOutput<'a> {
    pub bytes: &'a mut [u8],
    pub acks: [Option<(u32, u64)>; MAX_PLAYERS],
}

impl Room {
    pub(super) fn player_count(&self) -> usize {
        self.players.iter().flatten().count()
    }

    pub(super) fn join(&mut self, settings: Settings) -> Option<PlayerId> {
        let id = PlayerId(self.players.iter().position(Option::is_none)? as u16);
        self.restore_player(id, settings).then_some(id)
    }

    pub(super) fn restore_player(&mut self, id: PlayerId, settings: Settings) -> bool {
        let empty = self.player_count() == 0;
        let Some(slot @ None) = self.players.get_mut(usize::from(id.0)) else {
            return false;
        };
        if empty {
            self.settings = settings;
        }
        *slot = Some(Player::new(id));
        true
    }

    pub(super) fn leave(&mut self, id: PlayerId) {
        self.players[usize::from(id.0)] = None;
        if self.player_count() == 0 {
            self.settings = Settings::default();
            self.tick = 0;
            self.inputs_received = 0;
            self.snapshots_sent = 0;
            self.rng = RANDOM_SEED;
        }
    }

    pub(super) fn receive_input(&mut self, id: PlayerId, frame: InputFrame) {
        if let Some(player) = &mut self.players[usize::from(id.0)] {
            self.inputs_received += 1;
            if player.latest.is_none_or(|latest| frame.seq >= latest.seq) {
                player.latest = Some(frame);
                // 入力頻度に比例してティックの負荷が増えないよう、最新の射撃 1 発だけを残す。
                if frame.fire
                    && player.last_shot_seq.is_none_or(|seq| frame.seq > seq)
                    && player.pending_shot.is_none_or(|shot| frame.seq > shot.seq)
                {
                    player.pending_shot = Some(frame);
                }
            }
        }
    }

    pub(super) fn step(&mut self, server_time_ms: u64) -> TickOutput<'_> {
        self.tick = self.tick.wrapping_add(1);
        let dt = 1.0 / self.settings.tick_hz as f32;
        let mut targets = [(PlayerId(0), [0.0; 3].into()); MAX_PLAYERS];
        let mut count = 0;
        for player in self.players.iter_mut().flatten() {
            player.advance(dt);
            targets[count] = (
                player.state.id,
                player.history.at(self.settings.rewind).into(),
            );
            count += 1;
        }
        let targets = &targets[..count];
        let mut hits = 0;
        let mut acks = [None; MAX_PLAYERS];
        self.snapshot.players.clear();
        for player in self.players.iter_mut().flatten() {
            let id = player.state.id;
            if let Some(ray) = player.shot() {
                hits += u16::from(
                    hit::hitscan(&ray, SHOT_RANGE, id, targets, &self.blockers).is_some(),
                );
            }
            self.snapshot.players.push(player.state);
            acks[usize::from(id.0)] = Some(
                player
                    .latest
                    .map_or((0, 0), |frame| (frame.seq, frame.client_time_us)),
            );
        }
        for _ in 0..self.settings.rays {
            let ray = self.load_ray();
            hits += u16::from(
                hit::hitscan(
                    &ray,
                    SHOT_RANGE,
                    PlayerId(u16::MAX),
                    targets,
                    &self.blockers,
                )
                .is_some(),
            );
        }

        self.snapshot.tick = self.tick;
        self.snapshot.server_time_ms = server_time_ms;
        self.snapshot.hits = hits;
        let message = ServerMessage::Snapshot(Snapshot {
            players: mem::take(&mut self.snapshot.players),
            ..self.snapshot
        });
        self.encoded.clear();
        message.encode(&mut self.encoded);
        if let ServerMessage::Snapshot(snapshot) = message {
            self.snapshot.players = snapshot.players;
        }
        TickOutput {
            bytes: &mut self.encoded,
            acks,
        }
    }

    fn load_ray(&mut self) -> Ray {
        let x = (2.0 * self.random_unit() - 1.0) * ARENA_LIMIT;
        let z = (2.0 * self.random_unit() - 1.0) * ARENA_LIMIT;
        let yaw = TAU * self.random_unit();
        let pitch = (2.0 * self.random_unit() - 1.0).asin();
        Ray::from_yaw_pitch(hit::eye_position([x, 0.0, z].into()), yaw, pitch)
    }

    fn random_unit(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 / 16_777_216.0
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use edge_shared::{movement::MoveInput, protocol::patch_snapshot_ack};

    use super::*;

    fn frame(seq: u32, input: MoveInput, fire: bool) -> InputFrame {
        InputFrame {
            seq,
            client_time_us: u64::from(seq) * 1000,
            input,
            fire,
        }
    }

    fn snapshot(bytes: &[u8]) -> Snapshot {
        let ServerMessage::Snapshot(snapshot) = ServerMessage::decode(bytes).unwrap() else {
            panic!("Snapshot が必要です");
        };
        snapshot
    }

    fn place(room: &mut Room, id: PlayerId, position: [f32; 3], yaw: f32) {
        let player = room.players[usize::from(id.0)].as_mut().unwrap();
        player.state.position = position.into();
        player.state.yaw = yaw;
        player.history = PositionHistory::new(position);
    }

    #[test]
    fn fills_room_and_reuses_lowest_free_id() {
        let mut room = Room::default();
        let settings = Settings {
            tick_hz: 60,
            ..Settings::default()
        };
        assert_eq!(room.join(settings), Some(PlayerId(0)));
        for id in 1..MAX_PLAYERS as u16 {
            assert_eq!(room.join(Settings::default()), Some(PlayerId(id)));
        }
        assert_eq!(room.settings, settings);
        assert_eq!(room.join(settings), None);
        room.leave(PlayerId(7));
        room.leave(PlayerId(2));
        assert_eq!(room.join(settings), Some(PlayerId(2)));
        room.step(1);
        for id in 0..MAX_PLAYERS as u16 {
            room.leave(PlayerId(id));
        }
        assert_eq!(room.player_count(), 0);
        assert_eq!(room.settings, Settings::default());
        assert_eq!(room.tick, 0);
        assert_eq!(room.join(Settings::default()), Some(PlayerId(0)));
    }

    #[test]
    fn moves_forward_and_clamps_at_arena_edge() {
        let mut room = Room::default();
        let id = room.join(Settings::default()).unwrap();
        room.receive_input(
            id,
            frame(
                0,
                MoveInput {
                    forward: 2.0,
                    ..MoveInput::default()
                },
                false,
            ),
        );
        let state = snapshot(room.step(1).bytes).players[0];
        assert_eq!(
            state.position.to_array(),
            [0.0, 0.0, 8.0 - 5.0 / DEFAULT_TICK_HZ as f32]
        );
        for time in 2..=310 {
            room.step(time);
        }
        assert_eq!(
            snapshot(room.step(311).bytes).players[0].position.z,
            -ARENA_LIMIT
        );
    }

    #[test]
    fn shoots_once_per_sequence_and_obeys_cover() {
        let mut room = Room::default();
        let shooter = room.join(Settings::default()).unwrap();
        let target = room.join(Settings::default()).unwrap();
        place(&mut room, shooter, [0.0, 0.0, 6.0], 0.0);
        place(&mut room, target, [0.0, 0.0, 3.0], PI);
        let shot = frame(1, MoveInput::default(), true);
        room.receive_input(shooter, shot);
        let first = snapshot(room.step(1).bytes);
        assert_eq!(first.hits, 1);
        assert_eq!(first.players[0].flags, 1);
        room.receive_input(shooter, shot);
        let second = snapshot(room.step(2).bytes);
        assert_eq!(second.hits, 0);
        assert_eq!(second.players[0].flags, 0);

        place(&mut room, target, [0.0, 0.0, -3.0], PI);
        room.receive_input(shooter, frame(2, MoveInput::default(), true));
        let blocked = snapshot(room.step(3).bytes);
        assert_eq!(blocked.hits, 0);
        assert_eq!(blocked.players[0].flags, 1);
    }

    #[test]
    fn later_movement_keeps_pending_shot_and_its_aim() {
        let mut room = Room::default();
        let shooter = room.join(Settings::default()).unwrap();
        let target = room.join(Settings::default()).unwrap();
        place(&mut room, shooter, [0.0, 0.0, 6.0], 0.0);
        place(&mut room, target, [0.0, 0.0, 3.0], PI);

        room.receive_input(shooter, frame(1, MoveInput::default(), true));
        room.receive_input(
            shooter,
            frame(
                2,
                MoveInput {
                    yaw: PI,
                    pitch: 0.5,
                    ..MoveInput::default()
                },
                false,
            ),
        );

        let tick = room.step(1);
        assert_eq!(tick.acks[usize::from(shooter.0)], Some((2, 2000)));
        let fired = snapshot(tick.bytes);
        assert_eq!(fired.hits, 1);
        assert_eq!(fired.players[0].flags & 1, 1);
        assert_eq!(fired.players[0].yaw, PI);

        let next = snapshot(room.step(2).bytes);
        assert_eq!(next.hits, 0);
        assert_eq!(next.players[0].flags & 1, 0);
    }

    #[test]
    fn only_newest_shot_is_consumed_each_tick() {
        let mut room = Room::default();
        let shooter = room.join(Settings::default()).unwrap();
        let target = room.join(Settings::default()).unwrap();
        place(&mut room, shooter, [0.0, 0.0, 6.0], 0.0);
        place(&mut room, target, [0.0, 0.0, 3.0], PI);

        let old = frame(
            1,
            MoveInput {
                yaw: PI,
                ..MoveInput::default()
            },
            true,
        );
        let newest = frame(2, MoveInput::default(), true);
        room.receive_input(shooter, old);
        room.receive_input(shooter, newest);

        let fired = snapshot(room.step(1).bytes);
        assert_eq!(fired.hits, 1);
        assert_eq!(fired.players[0].flags & 1, 1);

        for time in 2..=3 {
            if time == 3 {
                room.receive_input(shooter, old);
                room.receive_input(shooter, newest);
            }
            let next = snapshot(room.step(time).bytes);
            assert_eq!(next.hits, 0);
            assert_eq!(next.players[0].flags & 1, 0);
        }
    }

    #[test]
    fn rewind_uses_past_positions_and_clamps_to_oldest() {
        for (rewind, expected) in [(0, 0), (1, 1), (64, 1)] {
            let settings = Settings {
                rewind,
                ..Settings::default()
            };
            let mut room = Room::default();
            let shooter = room.join(settings).unwrap();
            let target = room.join(settings).unwrap();
            place(&mut room, shooter, [0.0, 0.0, 6.0], 0.0);
            place(&mut room, target, [0.0, 0.0, 3.0], 0.0);
            room.receive_input(
                target,
                frame(
                    1,
                    MoveInput {
                        right: 1.0,
                        sprint: true,
                        ..MoveInput::default()
                    },
                    false,
                ),
            );
            room.step(1);
            room.receive_input(shooter, frame(1, MoveInput::default(), true));
            assert_eq!(snapshot(room.step(2).bytes).hits, expected);
        }
        let mut history = PositionHistory::new([0.0; 3]);
        for n in 1..=80 {
            history.push([n as f32, 0.0, 0.0]);
        }
        assert_eq!(history.at(0), [80.0, 0.0, 0.0]);
        assert_eq!(history.at(64), [16.0, 0.0, 0.0]);
    }

    #[test]
    fn load_rays_are_reproducible_across_room_resets() {
        let settings = Settings {
            rays: MAX_RAYS,
            ..Settings::default()
        };
        let mut room = Room::default();
        let mut run = || {
            let ids: Vec<_> = (0..MAX_PLAYERS)
                .map(|_| room.join(settings).unwrap())
                .collect();
            let hits: Vec<_> = (1..=6)
                .map(|time| snapshot(room.step(time).bytes).hits)
                .collect();
            for id in ids {
                room.leave(id);
            }
            hits
        };
        let first = run();
        assert!(first.iter().any(|&hits| hits != 0));
        assert_eq!(first, run());
    }

    #[test]
    fn snapshot_has_recipient_acks_and_ignores_old_input() {
        let mut room = Room::default();
        let first = room.join(Settings::default()).unwrap();
        let second = room.join(Settings::default()).unwrap();
        room.receive_input(first, frame(7, MoveInput::default(), false));
        room.receive_input(second, frame(12, MoveInput::default(), false));
        room.receive_input(second, frame(11, MoveInput::default(), true));

        let tick = room.step(1234);
        for (id, expected) in [(first, 7), (second, 12)] {
            let (seq, client_time) = tick.acks[usize::from(id.0)].unwrap();
            patch_snapshot_ack(tick.bytes, seq, client_time).unwrap();
            let decoded = snapshot(tick.bytes);
            assert_eq!(decoded.tick, 1);
            assert_eq!(decoded.server_time_ms, 1234);
            assert_eq!(decoded.players.len(), 2);
            assert_eq!(decoded.players[1].flags, 0);
            assert_eq!(decoded.ack_input_seq, expected);
            assert_eq!(decoded.ack_client_time_us, u64::from(expected) * 1000);
        }
    }
}
