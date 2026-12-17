//! 1対1の v6 と2対2の v7。計測用 v0 の Hello / Welcome と Ping / Pong を共用。
use super::{DecodeError, Reader, check_len};
use crate::{
    duel::{
        Arena, Duel, Events, Fighter, Input, MAX_HEALTH, RESPAWN_TICKS, SCORE_LIMIT,
        TICKS_PER_SECOND, TIME_LIMIT, team,
    },
    movement::{MoveInput, PlayerState},
    weapon::{Recoil, WeaponInput, WeaponKind, WeaponState},
};
use glam::Vec3;

// 地形は通信せず双方で生成する。旧マップの端末とは接続しない。
pub const VERSION: u16 = 6;
const COMMAND: u8 = 0x04;
const STATE: u8 = 0x84;
const SQUAD_STATE: u8 = 0x85;
pub const SQUAD_VERSION: u16 = 7;
/// 4人分のプレイヤーと、各自の被弾・攻撃元・撃破元、参加席ビット。
pub const SQUAD_STATE_LEN: usize = 400;
pub const COMMAND_LEN: usize = 25;
pub const STATE_LEN: usize = 199;

/// 1試合の間は1から単調増加。0はサーバーで一度も処理していないことを示す。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Command {
    pub seq: u32,
    motion: MoveInput,
    held: bool,
    loadout: WeaponKind,
    presses: [u8; 3],
}

impl Command {
    /// 短い押下は以後の入力にも累積回数を載せる。欠落した場合でも次の受信で検知できる。
    pub fn sample(&mut self, input: Input) {
        self.seq += 1;
        self.motion = MoveInput {
            jump: false,
            ..input.movement
        };
        self.held = input.weapon.trigger_held;
        self.loadout = input.loadout;
        for (count, pressed) in self.presses.iter_mut().zip([
            input.movement.jump,
            input.weapon.trigger_pressed,
            input.weapon.reload_pressed,
        ]) {
            *count = count.wrapping_add(u8::from(pressed));
        }
    }

    pub fn after(&self, previous: &Self) -> Input {
        let [jump, trigger_pressed, reload_pressed] =
            std::array::from_fn(|i| self.presses[i] != previous.presses[i]);
        Input {
            loadout: self.loadout,
            movement: MoveInput {
                jump,
                ..self.motion
            },
            weapon: WeaponInput {
                trigger_held: self.held,
                trigger_pressed,
                reload_pressed,
            },
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(COMMAND_LEN);
        out.push(COMMAND);
        out.extend(self.seq.to_le_bytes());
        let m = self.motion;
        for number in [m.forward, m.right, m.yaw, m.pitch] {
            out.extend(number.to_le_bytes());
        }
        out.push(
            u8::from(m.sprint)
                | u8::from(m.crouch) << 1
                | u8::from(self.held) << 2
                | u8::from(m.prone) << 3
                | (self.loadout as u8) << 4,
        );
        out.extend(self.presses);
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        let mut input = payload(bytes, COMMAND, COMMAND_LEN)?;
        let seq = input.u32()?;
        let forward = input.f32()?;
        let right = input.f32()?;
        let yaw = input.f32()?;
        let pitch = input.f32()?;
        let flags = input.u8()?;
        if seq == 0 || flags & !63 != 0 || forward.abs() > 1.0 || right.abs() > 1.0 {
            return Err(DecodeError::InvalidDuel);
        }
        Ok(Self {
            seq,
            motion: MoveInput {
                forward,
                right,
                yaw,
                pitch,
                sprint: flags & 1 != 0,
                crouch: flags & 2 != 0,
                prone: flags & 8 != 0,
                jump: false,
            },
            held: flags & 4 != 0,
            loadout: kind(flags >> 4)?,
            presses: input.take()?,
        })
    }
}

fn kind(code: u8) -> Result<WeaponKind, DecodeError> {
    WeaponKind::ALL
        .get(usize::from(code))
        .copied()
        .ok_or(DecodeError::InvalidDuel)
}

fn payload(bytes: &[u8], tag: u8, size: usize) -> Result<Reader<'_>, DecodeError> {
    check_len(bytes.len(), size)?;
    if bytes[0] != tag {
        return Err(DecodeError::UnknownTag(bytes[0]));
    }
    Ok(Reader(&bytes[1..]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    Waiting = 0,
    Playing = 1,
    Abandoned = 2,
}

/// 受信側が描画を飛ばしても、各タイプの通知を重複させずに再生できる。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cues {
    pub fired: u8,
    pub dry_fire: u8,
    pub hit: u8,
    pub defeated: u8,
    pub respawned: u8,
    pub wounded: u8,
    pub attacker: Option<usize>,
    pub killer: Option<usize>,
}

impl Cues {
    pub fn record<const N: usize>(&mut self, events: &Events<N>, slot: usize) {
        if N > 2
            && let Some(source) = events.attacker[slot]
        {
            self.wounded = self.wounded.wrapping_add(1);
            self.attacker = Some(source);
            if events.defeated[slot] {
                self.killer = Some(source);
            }
        }
        for (count, active) in [
            (&mut self.fired, events.shots[slot].is_some()),
            (&mut self.dry_fire, events.dry_fire[slot]),
            (&mut self.hit, events.hits[slot].is_some()),
            (&mut self.defeated, events.defeated[slot]),
            (&mut self.respawned, events.respawned[slot]),
        ] {
            *count = count.wrapping_add(u8::from(active));
        }
    }
}

#[derive(Debug, Clone)]
pub struct State {
    pub arena: Arena,
    pub tick: u32,
    pub phase: Phase,
    pub ack: [u32; 4],
    pub cues: [Cues; 4],
    /// 接続中の席。v6の待機中は人数を伝送しない。
    pub joined: u8,
    pub game: Duel,
}

impl State {
    pub fn encode(&self, out: &mut Vec<u8>) {
        let squad = self.game.is_squad();
        out.push(if squad { SQUAD_STATE } else { STATE });
        out.extend(self.tick.to_le_bytes());
        out.push(self.phase as u8);
        out.extend(self.game.remaining_ticks().to_le_bytes());
        for (i, player) in self.game.fighters().iter().enumerate() {
            out.extend(self.ack[i].to_le_bytes());
            let c = self.cues[i];
            out.extend([c.fired, c.dry_fire, c.hit, c.defeated, c.respawned]);
            if squad {
                out.extend([c.wounded, encode_seat(c.attacker), encode_seat(c.killer)]);
            }
            write_fighter(out, player);
        }
        if squad {
            out.push(self.joined);
        }
        out.push(self.arena as u8);
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        let squad = bytes.first() == Some(&SQUAD_STATE);
        let mut input = if squad {
            payload(bytes, SQUAD_STATE, SQUAD_STATE_LEN)?
        } else {
            payload(bytes, STATE, STATE_LEN)?
        };
        let tick = input.u32()?;
        let phase = match input.u8()? {
            0 => Phase::Waiting,
            1 => Phase::Playing,
            2 => Phase::Abandoned,
            _ => return Err(DecodeError::InvalidDuel),
        };
        let remaining = input.u32()?;
        if remaining > TIME_LIMIT * TICKS_PER_SECOND {
            return Err(DecodeError::InvalidDuel);
        }
        let mut ack = [0; 4];
        let mut cues = [Cues::default(); 4];
        let mut read = |i: usize| -> Result<_, DecodeError> {
            ack[i] = input.u32()?;
            let [fired, dry_fire, hit, defeated, respawned] = input.take()?;
            let c = &mut cues[i];
            *c = Cues {
                fired,
                dry_fire,
                hit,
                defeated,
                respawned,
                ..Cues::default()
            };
            if squad {
                c.wounded = input.u8()?;
                c.attacker = decode_seat(input.u8()?, i)?;
                c.killer = decode_seat(input.u8()?, i)?;
                if c.wounded != 0 && c.attacker.is_none() || c.defeated != 0 && c.killer.is_none() {
                    return Err(DecodeError::InvalidDuel);
                }
            }
            read_fighter(&mut input)
        };
        let a = read(0)?;
        let b = read(1)?;
        let (c, d) = if squad {
            (read(2)?, read(3)?)
        } else {
            (a.clone(), b.clone())
        };
        let joined = if squad { input.u8()? } else { 3 };
        if squad
            && (joined > 15
                || phase == Phase::Playing && joined != 15
                || a.score != c.score
                || b.score != d.score)
        {
            return Err(DecodeError::InvalidDuel);
        }
        let id = input.u8()?;
        let arena = Arena::ALL
            .into_iter()
            .find(|a| *a as u8 == id)
            .ok_or(DecodeError::InvalidDuel)?;
        Ok(Self {
            arena,
            tick,
            phase,
            ack,
            cues,
            joined,
            game: Duel::from_state(arena, [a, b, c, d], remaining, squad),
        })
    }

    /// 手元の表示だけを並べ替えて予測した移動を適用する。得点などの確定値はそのまま。
    pub fn view(&self, seat: usize, predicted: PlayerState) -> Duel {
        self.game.local_view(seat, predicted)
    }
}

fn encode_seat(value: Option<usize>) -> u8 {
    value.map_or(0, |i| (i + 1) as u8)
}
fn decode_seat(value: u8, victim: usize) -> Result<Option<usize>, DecodeError> {
    match value {
        0 => Ok(None),
        1..=4 if team(usize::from(value - 1)) != team(victim) => Ok(Some(usize::from(value - 1))),
        _ => Err(DecodeError::InvalidDuel),
    }
}

fn write_fighter(out: &mut Vec<u8>, fighter: &Fighter) {
    let body = fighter.body;
    let w = &fighter.weapon;
    out.push(
        u8::from(body.on_ground)
            | u8::from(body.crouching) << 1
            | u8::from(w.trigger_was_held) << 2
            | u8::from(w.reload_remaining.is_some()) << 3
            | u8::from(body.prone) << 4
            | u8::from(body.vaulting) << 5
            | (fighter.loadout as u8) << 6,
    );
    for x in body
        .position
        .to_array()
        .into_iter()
        .chain(body.velocity.to_array())
        .chain([
            body.eye_height,
            fighter.yaw,
            fighter.pitch,
            fighter.recoil.pitch,
            fighter.recoil.yaw,
            w.cooldown,
            w.reload_remaining.unwrap_or_default(),
        ])
    {
        out.extend(x.to_le_bytes());
    }
    out.extend(w.shots_fired.to_le_bytes());
    for n in [
        w.magazine,
        w.reserve,
        fighter.health,
        fighter.score,
        fighter.respawn_ticks,
        fighter.shield_ticks,
    ] {
        out.extend(n.to_le_bytes());
    }
}

fn read_fighter(input: &mut Reader<'_>) -> Result<Fighter, DecodeError> {
    let flags = input.u8()?;
    let body = PlayerState {
        position: Vec3::new(input.f32()?, input.f32()?, input.f32()?),
        velocity: Vec3::new(input.f32()?, input.f32()?, input.f32()?),
        eye_height: input.f32()?,
        on_ground: flags & 1 != 0,
        crouching: flags & 2 != 0,
        prone: flags & 16 != 0,
        vaulting: flags & 32 != 0,
    };
    let yaw = input.f32()?;
    let pitch = input.f32()?;
    let recoil = Recoil {
        pitch: input.f32()?,
        yaw: input.f32()?,
    };
    let weapon = WeaponState {
        cooldown: input.f32()?,
        reload_remaining: (flags & 8 != 0).then_some(input.f32()?),
        trigger_was_held: flags & 4 != 0,
        shots_fired: input.u64()?,
        magazine: input.u32()?,
        reserve: input.u32()?,
    };
    let fighter = Fighter {
        loadout: kind(flags >> 6)?,
        body,
        yaw,
        pitch,
        recoil,
        weapon,
        health: input.u32()?,
        score: input.u32()?,
        respawn_ticks: input.u32()?,
        shield_ticks: input.u32()?,
    };
    let spec = fighter.loadout.spec();
    if (body.prone && body.crouching)
        || (body.vaulting && (body.on_ground || body.prone || body.crouching))
        || fighter.weapon.magazine > spec.magazine_size
        || fighter.weapon.reserve > spec.reserve_ammo
        || fighter.health > MAX_HEALTH
        || fighter.score > SCORE_LIMIT
        || fighter.respawn_ticks > RESPAWN_TICKS
        || fighter.shield_ticks > TICKS_PER_SECOND
        || fighter.alive() != (fighter.respawn_ticks == 0)
    {
        return Err(DecodeError::InvalidDuel);
    }
    Ok(fighter)
}

#[cfg(test)]
mod tests;
