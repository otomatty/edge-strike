//! 試合の状態と固定時間刻みのシミュレーション。

use std::{f32::consts::TAU, mem};

use edge_shared::{
    constants::{DEFAULT_TICK_HZ, MAX_PLAYERS, TICK_RATES_HZ},
    duel::{Arena, basin, body_contact},
    hit::{self, Aabb, Ray},
    movement::{self, CollisionWorld, MoveTuning},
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Layout {
    #[default]
    Benchmark,
    Basin,
    Duel(Arena),
    Squad(Arena),
}

impl Layout {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Benchmark => "benchmark",
            Self::Basin => "basin",
            Self::Duel(arena) => arena.room_key(),
            Self::Squad(arena) => arena.squad_key(),
        }
    }

    pub(super) fn arena(self) -> Option<Arena> {
        match self {
            Self::Duel(arena) | Self::Squad(arena) => Some(arena),
            _ => None,
        }
    }

    pub(super) fn version(self) -> u16 {
        match self {
            Self::Duel(_) => edge_shared::protocol::duel::VERSION,
            Self::Squad(_) => edge_shared::protocol::duel::SQUAD_VERSION,
            _ => edge_shared::constants::PROTOCOL_VERSION,
        }
    }

    pub(super) fn capacity(self) -> usize {
        match self {
            Self::Benchmark => MAX_PLAYERS,
            Self::Basin | Self::Duel(_) => basin::SPAWNS.len(),
            Self::Squad(_) => edge_shared::duel::MAX_FIGHTERS,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Settings {
    pub layout: Layout,
    pub tick_hz: u32,
    pub timer: TimerMode,
    pub rays: u16,
    pub rewind: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            layout: Layout::default(),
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
            // 負荷計測は従来の配置だけで行い、部屋間で条件が変わらないようにする。
            && (self.layout == Layout::Benchmark || (self.rays == 0 && self.rewind == 0))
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

    fn interpolate(&self, rewind: usize, fraction: f32) -> [f32; 3] {
        let older = self.at(rewind);
        let newer = self.at(rewind - 1);
        std::array::from_fn(|axis| older[axis] + (newer[axis] - older[axis]) * fraction)
    }
}

fn rewind_fraction(index: usize) -> f32 {
    ((index % MAX_PLAYERS) as f32 + 0.5) / MAX_PLAYERS as f32
}

struct Player {
    state: PlayerState,
    body: Option<movement::PlayerState>,
    history: Option<PositionHistory>,
    latest: Option<InputFrame>,
    pending_jump: bool,
    pending_shot: Option<InputFrame>,
}

impl Player {
    fn new(id: PlayerId, settings: Settings) -> Self {
        let (angle, position, body) = match settings.layout {
            Layout::Benchmark => {
                let angle = f32::from(id.0) * TAU / 16.0;
                let (sin, cos) = angle.sin_cos();
                (angle, [8.0 * sin, 0.0, 8.0 * cos], None)
            }
            Layout::Basin | Layout::Duel(_) | Layout::Squad(_) => {
                let spawn = settings
                    .layout
                    .arena()
                    .unwrap_or_default()
                    .site()
                    .squad_spawns()[usize::from(id.0)];
                let body = movement::PlayerState {
                    position: spawn.position,
                    on_ground: true,
                    eye_height: MoveTuning::DEFAULT.standing_eye_height,
                    ..movement::PlayerState::default()
                };
                (spawn.yaw, spawn.position.to_array(), Some(body))
            }
        };
        Self {
            body,
            state: PlayerState {
                id,
                position: position.into(),
                yaw: angle,
                pitch: 0.0,
                flags: 0,
            },
            history: (settings.rewind > 0).then(|| PositionHistory::new(position)),
            latest: None,
            pending_jump: false,
            pending_shot: None,
        }
    }

    fn advance(&mut self, dt: f32, world: Option<&CollisionWorld>) {
        self.state.flags = 0;
        if let (Some(body), Some(world)) = (&mut self.body, world) {
            if let Some(frame) = self.latest {
                let input = movement::MoveInput {
                    jump: mem::take(&mut self.pending_jump),
                    ..frame.input
                };
                *body = movement::step(body, &input, dt, world, &MoveTuning::DEFAULT);
                self.state.position = body.position;
                self.state.yaw = frame.input.yaw;
                self.state.pitch = frame
                    .input
                    .pitch
                    .clamp(-89_f32.to_radians(), 89_f32.to_radians());
            }
        } else if let Some(frame) = self.latest {
            // 計測マップの移動条件は既存の結果と比較できるように維持する。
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
        if let Some(history) = &mut self.history {
            history.push(self.state.position.to_array());
        }
    }

    fn shot(&mut self) -> Option<Ray> {
        let frame = self.pending_shot.take()?;
        self.state.flags = 1;
        let (origin, limit) = match self.body {
            Some(body) => {
                let mut eye = body.position;
                eye.y += body.eye_height;
                (eye, 89_f32.to_radians())
            }
            None => (hit::eye_position(self.state.position), 1.5),
        };
        Some(Ray::from_yaw_pitch(
            origin,
            frame.input.yaw,
            frame.input.pitch.clamp(-limit, limit),
        ))
    }
}

pub(super) struct Room {
    players: [Option<Player>; MAX_PLAYERS],
    pub settings: Settings,
    pub tick: u32,
    pub inputs_received: u64,
    pub snapshots_sent: u64,
    pub ticks_skipped: u64,
    rng: u32,
    blockers: [Aabb; 4],
    basin: Option<CollisionWorld>,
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
            ticks_skipped: 0,
            rng: RANDOM_SEED,
            basin: None,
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
        let active = if empty { settings } else { self.settings };
        if !active.valid()
            || active.layout.arena() != settings.layout.arena()
            || active.layout.version() != settings.layout.version()
            || (active.layout.arena().is_some()
                && active.tick_hz != edge_shared::duel::TICKS_PER_SECOND)
            || usize::from(id.0) >= active.layout.capacity()
        {
            return false;
        }
        let Some(slot @ None) = self.players.get_mut(usize::from(id.0)) else {
            return false;
        };
        if empty {
            self.settings = settings;
            self.basin = (settings.layout == Layout::Basin).then(basin::collision);
        }
        *slot = Some(Player::new(id, self.settings));
        true
    }

    pub(super) fn leave(&mut self, id: PlayerId) {
        self.players[usize::from(id.0)] = None;
        if self.player_count() == 0 {
            self.settings = Settings::default();
            self.basin = None;
            self.tick = 0;
            self.inputs_received = 0;
            self.snapshots_sent = 0;
            self.ticks_skipped = 0;
            self.rng = RANDOM_SEED;
        }
    }

    pub(super) fn skip_ticks(&mut self, count: u64) {
        // 飛ばした分はティック番号と累計だけを進め、シミュレーションは進めない。
        self.tick = self.tick.wrapping_add(count as u32);
        self.ticks_skipped += count;
    }

    pub(super) fn receive_input(&mut self, id: PlayerId, frame: InputFrame) {
        if let Some(Some(player)) = self.players.get_mut(usize::from(id.0)) {
            // 計測用の受信数には再送も含める。連番は周回を考慮し、半周未満だけ進んだものを受理する。
            self.inputs_received += 1;
            if player.latest.is_none_or(|latest| {
                let delta = frame.seq.wrapping_sub(latest.seq);
                delta != 0 && delta < 1 << 31
            }) {
                player.latest = Some(frame);
                // 移動やキーを離した通知が続いても、次の移動計算まで押下を残す。
                player.pending_jump |= player.body.is_some() && frame.input.jump;
                // 入力頻度に比例してティックの負荷が増えないよう、最新の射撃 1 発だけを残す。
                if frame.fire {
                    player.pending_shot = Some(frame);
                }
            }
        }
    }

    // 巻き戻し量は部屋で共通の固定値で、射手ごとの遅延からは決めない。
    // 発砲時刻の検証や、射手の位置とプレイヤーの姿勢・向きの巻き戻しは行わない。
    pub(super) fn step(&mut self, server_time_ms: u64) -> TickOutput<'_> {
        self.tick = self.tick.wrapping_add(1);
        let dt = 1.0 / self.settings.tick_hz as f32;
        let rewind = self.settings.rewind;
        let mut targets = [(PlayerId(0), [0.0; 3].into()); MAX_PLAYERS];
        let mut shots = [None; MAX_PLAYERS];
        let mut acks = [None; MAX_PLAYERS];
        self.snapshot.players.clear();
        for (index, player) in self.players.iter_mut().flatten().enumerate() {
            player.advance(dt, self.basin.as_ref());
            let id = player.state.id;
            if rewind == 0 {
                targets[index] = (id, player.state.position);
            }
            shots[usize::from(id.0)] = player.shot();
            self.snapshot.players.push(player.state);
            acks[usize::from(id.0)] = Some(
                player
                    .latest
                    .map_or((0, 0), |frame| (frame.seq, frame.client_time_us)),
            );
        }
        let targets = &mut targets[..self.snapshot.players.len()];
        let mut hitscan = |room: &Self, ray: &Ray, shooter, index| {
            if let Some(world) = &room.basin {
                return u16::from(room.players.iter().flatten().any(|player| {
                    player.state.id != shooter
                        && player.body.as_ref().is_some_and(|body| {
                            body_contact(ray, body, world, &MoveTuning::DEFAULT).is_some()
                        })
                }));
            }
            if rewind > 0 {
                let fraction = rewind_fraction(index);
                for (target, player) in targets.iter_mut().zip(room.players.iter().flatten()) {
                    let history = player.history.as_ref().expect("位置履歴が必要です");
                    *target = (
                        player.state.id,
                        history.interpolate(rewind, fraction).into(),
                    );
                }
            }
            u16::from(hit::hitscan(ray, SHOT_RANGE, shooter, targets, &room.blockers).is_some())
        };
        let mut hits = 0;
        for (index, shot) in shots.into_iter().enumerate() {
            if let Some(ray) = shot {
                hits += hitscan(self, &ray, PlayerId(index as u16), index);
            }
        }
        for index in 0..self.settings.rays {
            let ray = self.load_ray();
            hits += hitscan(self, &ray, PlayerId(u16::MAX), usize::from(index));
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
        if let Some(history) = &mut player.history {
            *history = PositionHistory::new(position);
        }
    }

    #[test]
    fn district_is_locked_until_the_room_empties() {
        let settings = |arena| Settings {
            layout: Layout::Duel(arena),
            tick_hz: 60,
            ..Default::default()
        };
        let mut room = Room::default();
        for arena in Arena::ALL {
            let id = room.join(settings(arena)).unwrap();
            for alternate in Arena::ALL.into_iter().filter(|&a| a != arena) {
                assert_eq!(room.join(settings(alternate)), None);
            }
            let other = room.join(settings(arena)).unwrap();
            room.leave(id);
            room.leave(other);
        }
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
    fn basin_retains_short_jump_until_one_step_and_keeps_latest_movement() {
        for tick_hz in [30, 60] {
            let settings = Settings {
                tick_hz,
                layout: Layout::Basin,
                ..Settings::default()
            };
            let mut room = Room::default();
            let id = room.join(settings).unwrap();
            let jump = MoveInput {
                jump: true,
                ..MoveInput::default()
            };
            let released = MoveInput {
                right: 1.0,
                ..MoveInput::default()
            };
            room.receive_input(id, frame(1, jump, false));
            room.receive_input(id, frame(2, released, false));
            room.skip_ticks(2);
            let first = room.step(1);
            assert_eq!(first.acks[usize::from(id.0)], Some((2, 2000)));
            let position = snapshot(first.bytes).players[0].position;
            assert!(position.y > 0.0, "短い入力で跳ばなかった");
            assert!(position.x > 0.0, "同時に届いた移動が失われた");
            room.receive_input(id, frame(3, MoveInput::default(), false));
            for time in 2..=90 {
                room.step(time);
            }
            assert_eq!(snapshot(room.step(91).bytes).players[0].position.y, 0.);
            for old in [1, 3] {
                room.receive_input(id, frame(old, jump, false));
                assert_eq!(snapshot(room.step(92).bytes).players[0].position.y, 0.);
            }
            room.receive_input(id, frame(4, jump, false));
            assert!(snapshot(room.step(93).bytes).players[0].position.y > 0.);
        }
    }

    #[test]
    fn basin_matches_local_positions_cover_and_capacity_then_resets() {
        let settings = Settings {
            tick_hz: 60,
            layout: Layout::Basin,
            ..Settings::default()
        };
        let mut room = Room::default();
        let first = room.join(settings).unwrap();
        let second = room.join(settings).unwrap();
        assert_eq!(room.join(settings), None);
        let world = basin::collision();
        let tuning = MoveTuning::DEFAULT;
        let mut local = edge_shared::duel::Duel::new(basin::SPAWNS, &world, &tuning);
        for tick in 1..=56 {
            let inputs: [_; 2] = std::array::from_fn(|i| {
                let movement = MoveInput {
                    yaw: basin::SPAWNS[i].yaw,
                    right: match (tick, i) {
                        (2..=41, 0) => 1.0,
                        (2..=41, 1) => -1.0,
                        _ => 0.0,
                    },
                    ..MoveInput::default()
                };
                let fire = i == 0 && (tick == 1 || tick == 56);
                room.receive_input([first, second][i], frame(tick, movement, fire));
                edge_shared::duel::Input {
                    loadout: Default::default(),
                    movement,
                    weapon: edge_shared::weapon::WeaponInput {
                        trigger_pressed: fire,
                        ..Default::default()
                    },
                }
            });
            let events = local.tick(inputs, &world, &tuning);
            let data = snapshot(room.step(u64::from(tick)).bytes);
            for (remote, fighter) in data.players.iter().zip(local.fighters()) {
                assert_eq!(remote.position, fighter.body.position);
            }
            assert_eq!(data.hits, u16::from(events.hits[0].is_some()));
            assert_eq!(data.hits, u16::from(tick == 56));
        }
        room.leave(first);
        room.leave(second);
        assert!(room.basin.is_none());
        assert_eq!(room.settings, Settings::default());
        assert!(room.join(Settings::default()).is_some());
        assert_eq!(snapshot(room.step(57).bytes).players[0].position.z, 8.0);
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
    fn disabled_rewind_does_not_record_positions() {
        let mut room = Room::default();
        let id = room.join(Settings::default()).unwrap();
        for time in 1..=2 * HISTORY_LEN as u64 {
            room.step(time);
            let player = room.players[usize::from(id.0)].as_ref().unwrap();
            assert!(
                player.history.is_none(),
                "巻き戻しなしでは位置履歴を作らない"
            );
        }
    }

    #[test]
    fn rewind_interpolates_between_adjacent_positions() {
        let mut history = PositionHistory::new([0.0, 2.0, -4.0]);
        history.push([4.0, 6.0, -8.0]);
        history.push([12.0, 0.0, 0.0]);
        assert_eq!(
            history.interpolate(2, 0.25),
            [1.0, 3.0, -5.0],
            "2ティック前から1ティック前へ4分の1進んだ位置になる"
        );
    }

    #[test]
    fn rewind_fraction_uses_player_id_or_ray_index() {
        for (index, expected) in [(0, 0.5 / 16.0), (15, 15.5 / 16.0), (4095, 15.5 / 16.0)] {
            let fraction = rewind_fraction(index);
            assert!((0.0..1.0).contains(&fraction), "補間係数が範囲外です");
            assert_eq!(fraction, expected, "補間係数が番号に対応していません");
        }
    }

    #[test]
    fn rewind_hits_moving_target_at_interpolated_position() {
        for (rewind, expected) in [(0, 0), (2, 1)] {
            let settings = Settings {
                rewind,
                ..Settings::default()
            };
            let mut room = Room::default();
            let shooter = room.join(settings).unwrap();
            let target = room.join(settings).unwrap();
            place(&mut room, shooter, [0.0, 0.0, 6.0], 0.0);
            place(&mut room, target, [0.0, 0.0, 3.0], 0.0);
            room.step(1);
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
            room.step(2);
            room.receive_input(shooter, frame(1, MoveInput::default(), true));
            let fired = snapshot(room.step(3).bytes);
            assert_eq!(fired.hits, expected, "巻き戻し量 {rewind} での命中数");
            assert_eq!(
                fired.players[1].position.x,
                2.0 * (8.0 * (1.0 / DEFAULT_TICK_HZ as f32)),
                "Snapshot には標的の現在位置を載せる"
            );
        }
    }

    #[test]
    fn load_rays_are_reproducible_across_room_resets() {
        for rewind in [0, 6] {
            let settings = Settings {
                rays: MAX_RAYS,
                rewind,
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
            assert!(
                first.iter().any(|&hits| hits != 0),
                "命中が一度もありません"
            );
            assert_eq!(
                first,
                run(),
                "巻き戻し量 {rewind} で部屋をリセットした後の命中数"
            );
        }
    }

    #[test]
    #[ignore = "計測用。--ignored --nocapture を付けて実行する"]
    fn step_cost_with_and_without_rewind() {
        use std::{
            hint::black_box,
            time::{Duration, Instant},
        };

        const WARMUP_TICKS: u32 = 200;
        const MEASURED_TICKS: u32 = 2_000;

        for rays in [0, 500, 4096] {
            let mut baseline = 0.0;
            for rewind in [0, 6, 12] {
                let settings = Settings {
                    tick_hz: 60,
                    rays,
                    rewind,
                    ..Settings::default()
                };
                let mut room = Room::default();
                let players = [0.0, 0.001, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0].map(|yaw| {
                    let id = room.join(settings).unwrap();
                    let input = MoveInput {
                        forward: 1.0,
                        yaw,
                        ..MoveInput::default()
                    };
                    (id, input)
                });
                // 負荷用レイがなくても、計測区間の序盤に射撃が当たるよう遮蔽物の外に2人並べる。
                place(&mut room, players[0].0, [15.0, 0.0, 30.0], players[0].1.yaw);
                place(&mut room, players[1].0, [15.0, 0.0, 27.0], players[1].1.yaw);

                let mut elapsed = Duration::ZERO;
                let mut hits = 0;
                for seq in 1..=WARMUP_TICKS + MEASURED_TICKS {
                    for (id, input) in players {
                        room.receive_input(id, frame(seq, input, seq.is_multiple_of(10)));
                    }
                    let server_time_ms = u64::from(seq) * 1000 / u64::from(settings.tick_hz);
                    if seq <= WARMUP_TICKS {
                        room.step(server_time_ms);
                    } else {
                        let start = Instant::now();
                        black_box(room.step(server_time_ms));
                        elapsed += start.elapsed();
                        hits += u32::from(room.snapshot.hits);
                    }
                }
                assert!(
                    hits > 0,
                    "rays={rays} rewind={rewind} の計測中に命中がありません"
                );

                let micros = elapsed.as_secs_f64() * 1_000_000.0 / f64::from(MEASURED_TICKS);
                let ratio = if rewind == 0 {
                    baseline = micros;
                    1.0
                } else {
                    micros / baseline
                };
                println!(
                    "rays={rays} rewind={rewind} 1 ティックあたり {micros:.1} マイクロ秒 (rewind=0 の {ratio:.2} 倍)"
                );
            }
        }
    }

    #[test]
    fn skipped_ticks_are_visible_until_room_is_empty() {
        let mut room = Room::default();
        let settings = Settings {
            timer: TimerMode::Timeout,
            ..Settings::default()
        };
        let first = room.join(settings).unwrap();
        let second = room.join(settings).unwrap();
        let before = snapshot(room.step(1).bytes).tick;
        room.skip_ticks(3);
        let after = snapshot(room.step(2).bytes).tick;
        assert_eq!(
            after,
            before + 4,
            "次の Snapshot のティック番号に欠番が出る"
        );
        assert_eq!(room.ticks_skipped, 3, "飛ばした回数を数える");
        room.leave(first);
        assert_eq!(room.ticks_skipped, 3, "参加者が残っている間は累計を保つ");
        room.leave(second);
        assert_eq!(room.ticks_skipped, 0, "空室に戻ったら累計を初期化する");
    }

    #[test]
    fn duplicate_cannot_replace_movement_fire_or_ack_timestamp() {
        let mut room = Room::default();
        let id = room.join(Settings::default()).unwrap();
        room.receive_input(id, frame(7, MoveInput::default(), false));
        let mut duplicate = frame(
            7,
            MoveInput {
                forward: 1.0,
                yaw: PI,
                ..MoveInput::default()
            },
            true,
        );
        duplicate.client_time_us = 9900;
        for time in 1..=2 {
            room.receive_input(id, duplicate);
            let tick = room.step(time);
            assert_eq!(tick.acks[usize::from(id.0)], Some((7, 7000)));
            let player = snapshot(tick.bytes).players[0];
            assert_eq!(player.position.to_array(), [0.0, 0.0, 8.0]);
            assert_eq!(player.yaw, 0.0);
            assert_eq!(player.flags, 0);
        }
        assert_eq!(room.inputs_received, 3);
    }

    #[test]
    fn wrapped_sequence_is_newer_but_old_and_ambiguous_packets_are_ignored() {
        let mut room = Room::default();
        let id = room.join(Settings::default()).unwrap();
        for seq in [u32::MAX, 0] {
            room.receive_input(id, frame(seq, MoveInput::default(), true));
            let tick = room.step(1);
            assert_eq!(tick.acks[usize::from(id.0)].unwrap().0, seq);
            assert_eq!(snapshot(tick.bytes).players[0].flags, 1);
        }
        for seq in [u32::MAX, 1 << 31] {
            room.receive_input(id, frame(seq, MoveInput::default(), true));
        }
        let tick = room.step(2);
        assert_eq!(tick.acks[usize::from(id.0)].unwrap().0, 0);
        assert_eq!(snapshot(tick.bytes).players[0].flags, 0);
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
