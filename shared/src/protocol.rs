//! クライアントと試合サーバーが交換するメッセージの型。

pub mod duel;

use std::fmt;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::{constants::MAX_PLAYERS, movement::MoveInput};

pub const HELLO_LEN: usize = 3;
pub const INPUT_LEN: usize = 30;
pub const PING_LEN: usize = 13;
pub const WELCOME_LEN: usize = 7;
pub const SNAPSHOT_HEADER_LEN: usize = 28;
pub const PLAYER_STATE_LEN: usize = 23;
pub const PONG_LEN: usize = 21;

const HELLO_TAG: u8 = 0x01;
const INPUT_TAG: u8 = 0x02;
const PING_TAG: u8 = 0x03;
const WELCOME_TAG: u8 = 0x81;
const SNAPSHOT_TAG: u8 = 0x82;
const PONG_TAG: u8 = 0x83;

const JUMP_BUTTON: u8 = 1 << 0;
const SPRINT_BUTTON: u8 = 1 << 1;
const FIRE_BUTTON: u8 = 1 << 2;
const CROUCH_BUTTON: u8 = 1 << 3;
const INPUT_BUTTONS: u8 = JUMP_BUTTON | SPRINT_BUTTON | FIRE_BUTTON | CROUCH_BUTTON;

const ACK_INPUT_SEQ_OFFSET: usize = 13;
const ACK_CLIENT_TIME_US_OFFSET: usize = ACK_INPUT_SEQ_OFFSET + size_of::<u32>();
const ACK_END: usize = ACK_CLIENT_TIME_US_OFFSET + size_of::<u64>();

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayerId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClientMessage {
    Hello { protocol_version: u16 },
    Input(InputFrame),
    Ping { seq: u32, client_time_us: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InputFrame {
    pub seq: u32,
    /// ボットの単調時計による送信時刻（マイクロ秒）。サーバーはそのまま返す。
    pub client_time_us: u64,
    pub input: MoveInput,
    pub fire: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServerMessage {
    Welcome {
        protocol_version: u16,
        player_id: PlayerId,
        tick_hz: u8,
        max_players: u8,
    },
    Snapshot(Snapshot),
    Pong {
        seq: u32,
        client_time_us: u64,
        server_time_ms: u64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub tick: u32,
    /// サーバーの壁時計による診断用の時刻（ミリ秒）。
    pub server_time_ms: u64,
    /// 受け手の最後に処理された入力の連番。未受信時は 0。
    pub ack_input_seq: u32,
    /// 上記の入力に付いていた時刻（マイクロ秒）。未受信時は 0。
    pub ack_client_time_us: u64,
    /// このティックで命中と判定した数。
    pub hits: u16,
    pub players: Vec<PlayerState>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerState {
    pub id: PlayerId,
    /// 足元（底面の中心）。
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    /// ビット 0 はこのティックでの発砲を表す。
    pub flags: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    Empty,
    UnknownTag(u8),
    NotSnapshot(u8),
    TooShort,
    TrailingBytes,
    TooManyPlayers(u8),
    NonFiniteFloat,
    UndefinedButtons(u8),
    InvalidDuel,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDuel => f.write_str("対戦データが不正です"),
            Self::Empty => f.write_str("メッセージが空です"),
            Self::UnknownTag(tag) => write!(f, "未知のメッセージタグ {tag:#04x}"),
            Self::NotSnapshot(tag) => write!(f, "Snapshot 以外のメッセージタグ {tag:#04x}"),
            Self::TooShort => f.write_str("メッセージの長さが不足しています"),
            Self::TrailingBytes => f.write_str("メッセージの末尾に余分なバイトがあります"),
            Self::TooManyPlayers(count) => write!(f, "プレイヤー数 {count} が上限を超えています"),
            Self::NonFiniteFloat => f.write_str("有限でない浮動小数が含まれています"),
            Self::UndefinedButtons(bits) => write!(f, "未定義のボタンビット {bits:#04x}"),
        }
    }
}

impl std::error::Error for DecodeError {}

impl ClientMessage {
    /// メッセージを `out` の末尾に追記する。
    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Hello { protocol_version } => {
                out.push(HELLO_TAG);
                out.extend_from_slice(&protocol_version.to_le_bytes());
            }
            Self::Input(frame) => {
                out.push(INPUT_TAG);
                out.extend_from_slice(&frame.seq.to_le_bytes());
                out.extend_from_slice(&frame.client_time_us.to_le_bytes());
                let input = frame.input;
                for value in [input.forward, input.right, input.yaw, input.pitch] {
                    out.extend_from_slice(&value.to_le_bytes());
                }
                let buttons = (u8::from(input.jump) * JUMP_BUTTON)
                    | (u8::from(input.sprint) * SPRINT_BUTTON)
                    | (u8::from(frame.fire) * FIRE_BUTTON)
                    | (u8::from(input.crouch) * CROUCH_BUTTON);
                out.push(buttons);
            }
            Self::Ping {
                seq,
                client_time_us,
            } => {
                out.push(PING_TAG);
                out.extend_from_slice(&seq.to_le_bytes());
                out.extend_from_slice(&client_time_us.to_le_bytes());
            }
        }
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        let (tag, payload) = split_tag(bytes)?;
        let mut reader = Reader(payload);
        match tag {
            HELLO_TAG => {
                check_len(bytes.len(), HELLO_LEN)?;
                Ok(Self::Hello {
                    protocol_version: reader.u16()?,
                })
            }
            INPUT_TAG => {
                check_len(bytes.len(), INPUT_LEN)?;
                let seq = reader.u32()?;
                let client_time_us = reader.u64()?;
                let forward = reader.f32()?;
                let right = reader.f32()?;
                let yaw = reader.f32()?;
                let pitch = reader.f32()?;
                let buttons = reader.u8()?;
                let undefined_buttons = buttons & !INPUT_BUTTONS;
                if undefined_buttons != 0 {
                    return Err(DecodeError::UndefinedButtons(undefined_buttons));
                }
                Ok(Self::Input(InputFrame {
                    seq,
                    client_time_us,
                    input: MoveInput {
                        forward,
                        right,
                        yaw,
                        pitch,
                        jump: buttons & JUMP_BUTTON != 0,
                        sprint: buttons & SPRINT_BUTTON != 0,
                        crouch: buttons & CROUCH_BUTTON != 0,
                        prone: false,
                    },
                    fire: buttons & FIRE_BUTTON != 0,
                }))
            }
            PING_TAG => {
                check_len(bytes.len(), PING_LEN)?;
                Ok(Self::Ping {
                    seq: reader.u32()?,
                    client_time_us: reader.u64()?,
                })
            }
            _ => Err(DecodeError::UnknownTag(tag)),
        }
    }
}

impl ServerMessage {
    /// メッセージを `out` の末尾に追記する。
    ///
    /// # パニック
    /// Snapshot の人数が `u8` に収まらない場合にパニックする。
    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Welcome {
                protocol_version,
                player_id,
                tick_hz,
                max_players,
            } => {
                out.push(WELCOME_TAG);
                out.extend_from_slice(&protocol_version.to_le_bytes());
                out.extend_from_slice(&player_id.0.to_le_bytes());
                out.extend_from_slice(&[*tick_hz, *max_players]);
            }
            Self::Snapshot(snapshot) => {
                let count = u8::try_from(snapshot.players.len())
                    .expect("Snapshot の人数が u8 に収まりません");
                out.reserve(SNAPSHOT_HEADER_LEN + snapshot.players.len() * PLAYER_STATE_LEN);
                out.push(SNAPSHOT_TAG);
                out.extend_from_slice(&snapshot.tick.to_le_bytes());
                out.extend_from_slice(&snapshot.server_time_ms.to_le_bytes());
                out.extend_from_slice(&snapshot.ack_input_seq.to_le_bytes());
                out.extend_from_slice(&snapshot.ack_client_time_us.to_le_bytes());
                out.extend_from_slice(&snapshot.hits.to_le_bytes());
                out.push(count);
                for player in &snapshot.players {
                    out.extend_from_slice(&player.id.0.to_le_bytes());
                    for component in player.position.to_array() {
                        out.extend_from_slice(&component.to_le_bytes());
                    }
                    out.extend_from_slice(&player.yaw.to_le_bytes());
                    out.extend_from_slice(&player.pitch.to_le_bytes());
                    out.push(player.flags);
                }
            }
            Self::Pong {
                seq,
                client_time_us,
                server_time_ms,
            } => {
                out.push(PONG_TAG);
                out.extend_from_slice(&seq.to_le_bytes());
                out.extend_from_slice(&client_time_us.to_le_bytes());
                out.extend_from_slice(&server_time_ms.to_le_bytes());
            }
        }
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        let (tag, payload) = split_tag(bytes)?;
        let mut reader = Reader(payload);
        match tag {
            WELCOME_TAG => {
                check_len(bytes.len(), WELCOME_LEN)?;
                Ok(Self::Welcome {
                    protocol_version: reader.u16()?,
                    player_id: PlayerId(reader.u16()?),
                    tick_hz: reader.u8()?,
                    max_players: reader.u8()?,
                })
            }
            SNAPSHOT_TAG => {
                let count = snapshot_count(bytes)?;
                let tick = reader.u32()?;
                let server_time_ms = reader.u64()?;
                let ack_input_seq = reader.u32()?;
                let ack_client_time_us = reader.u64()?;
                let hits = reader.u16()?;
                reader.u8()?;
                let mut players = Vec::with_capacity(count);
                for _ in 0..count {
                    players.push(PlayerState {
                        id: PlayerId(reader.u16()?),
                        position: Vec3::new(reader.f32()?, reader.f32()?, reader.f32()?),
                        yaw: reader.f32()?,
                        pitch: reader.f32()?,
                        flags: reader.u8()?,
                    });
                }
                Ok(Self::Snapshot(Snapshot {
                    tick,
                    server_time_ms,
                    ack_input_seq,
                    ack_client_time_us,
                    hits,
                    players,
                }))
            }
            PONG_TAG => {
                check_len(bytes.len(), PONG_LEN)?;
                Ok(Self::Pong {
                    seq: reader.u32()?,
                    client_time_us: reader.u64()?,
                    server_time_ms: reader.u64()?,
                })
            }
            _ => Err(DecodeError::UnknownTag(tag)),
        }
    }
}

/// 符号化済み Snapshot の受け手ごとの確認応答を書き換える。
pub fn patch_snapshot_ack(
    buf: &mut [u8],
    ack_input_seq: u32,
    ack_client_time_us: u64,
) -> Result<(), DecodeError> {
    let (tag, _) = split_tag(buf)?;
    if tag != SNAPSHOT_TAG {
        return Err(DecodeError::NotSnapshot(tag));
    }
    snapshot_count(buf)?;
    buf[ACK_INPUT_SEQ_OFFSET..ACK_CLIENT_TIME_US_OFFSET]
        .copy_from_slice(&ack_input_seq.to_le_bytes());
    buf[ACK_CLIENT_TIME_US_OFFSET..ACK_END].copy_from_slice(&ack_client_time_us.to_le_bytes());
    Ok(())
}

fn split_tag(bytes: &[u8]) -> Result<(u8, &[u8]), DecodeError> {
    bytes
        .split_first()
        .map(|(&tag, payload)| (tag, payload))
        .ok_or(DecodeError::Empty)
}

fn check_len(actual: usize, expected: usize) -> Result<(), DecodeError> {
    match actual.cmp(&expected) {
        std::cmp::Ordering::Less => Err(DecodeError::TooShort),
        std::cmp::Ordering::Equal => Ok(()),
        std::cmp::Ordering::Greater => Err(DecodeError::TrailingBytes),
    }
}

fn snapshot_count(bytes: &[u8]) -> Result<usize, DecodeError> {
    let count = *bytes
        .get(SNAPSHOT_HEADER_LEN - 1)
        .ok_or(DecodeError::TooShort)?;
    if usize::from(count) > MAX_PLAYERS {
        return Err(DecodeError::TooManyPlayers(count));
    }
    let count = usize::from(count);
    check_len(bytes.len(), SNAPSHOT_HEADER_LEN + count * PLAYER_STATE_LEN)?;
    Ok(count)
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        let (head, tail) = self.0.split_first_chunk().ok_or(DecodeError::TooShort)?;
        self.0 = tail;
        Ok(*head)
    }

    fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(u8::from_le_bytes(self.take()?))
    }

    fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_le_bytes(self.take()?))
    }

    fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes(self.take()?))
    }

    fn u64(&mut self) -> Result<u64, DecodeError> {
        Ok(u64::from_le_bytes(self.take()?))
    }

    fn f32(&mut self) -> Result<f32, DecodeError> {
        let value = f32::from_le_bytes(self.take()?);
        if value.is_finite() {
            Ok(value)
        } else {
            Err(DecodeError::NonFiniteFloat)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEQ: u32 = 0x0403_0201;
    const CLIENT_TIME: u64 = 0x0c0b_0a09_0807_0605;

    fn input() -> ClientMessage {
        ClientMessage::Input(InputFrame {
            seq: SEQ,
            client_time_us: CLIENT_TIME,
            input: MoveInput {
                forward: 0.25,
                right: -0.5,
                jump: true,
                sprint: false,
                crouch: true,
                prone: false,
                yaw: 1.0,
                pitch: -0.25,
            },
            fire: true,
        })
    }

    fn snapshot(count: u16) -> Snapshot {
        Snapshot {
            tick: 120,
            server_time_ms: 1_777_123_456_789,
            ack_input_seq: SEQ,
            ack_client_time_us: CLIENT_TIME,
            hits: 257,
            players: (0..count)
                .map(|index| PlayerState {
                    id: PlayerId(300 + index),
                    position: Vec3::new(f32::from(index), 1.25, -2.5),
                    yaw: 0.75,
                    pitch: -0.125,
                    flags: (index % 2) as u8,
                })
                .collect(),
        }
    }

    fn check_message<T: fmt::Debug + PartialEq>(
        message: T,
        tag: u8,
        len: usize,
        encode: impl FnOnce(&T, &mut Vec<u8>),
        decode: impl Fn(&[u8]) -> Result<T, DecodeError>,
    ) {
        let mut bytes = vec![0xff];
        encode(&message, &mut bytes);
        assert_eq!(bytes[0], 0xff);
        let mut frame = bytes.split_off(1);
        assert_eq!(frame.len(), len);
        assert_eq!(frame[0], tag);
        assert_eq!(decode(&frame), Ok(message));
        assert_eq!(decode(&[]), Err(DecodeError::Empty));
        for end in 1..frame.len() {
            assert_eq!(decode(&frame[..end]), Err(DecodeError::TooShort));
        }
        frame.push(0);
        assert_eq!(decode(&frame), Err(DecodeError::TrailingBytes));
    }

    #[test]
    fn client_round_trips_and_checks_lengths() {
        for (message, tag, len) in [
            (
                ClientMessage::Hello {
                    protocol_version: 258,
                },
                0x01,
                3,
            ),
            (input(), 0x02, 30),
            (
                ClientMessage::Ping {
                    seq: SEQ,
                    client_time_us: CLIENT_TIME,
                },
                0x03,
                13,
            ),
        ] {
            check_message(
                message,
                tag,
                len,
                ClientMessage::encode,
                ClientMessage::decode,
            );
        }
    }

    #[test]
    fn server_round_trips_and_checks_lengths() {
        let messages = [
            (
                ServerMessage::Welcome {
                    protocol_version: 258,
                    player_id: PlayerId(503),
                    tick_hz: 60,
                    max_players: 16,
                },
                0x81,
                7,
            ),
            (
                ServerMessage::Pong {
                    seq: SEQ,
                    client_time_us: CLIENT_TIME,
                    server_time_ms: 1_777_123_456_789,
                },
                0x83,
                21,
            ),
            (ServerMessage::Snapshot(snapshot(0)), 0x82, 28),
            (ServerMessage::Snapshot(snapshot(1)), 0x82, 28 + 23),
            (ServerMessage::Snapshot(snapshot(16)), 0x82, 28 + 16 * 23),
        ];
        for (message, tag, len) in messages {
            check_message(
                message,
                tag,
                len,
                ServerMessage::encode,
                ServerMessage::decode,
            );
        }
    }

    #[test]
    fn input_wire_layout() {
        let mut bytes = Vec::new();
        input().encode(&mut bytes);
        assert_eq!(
            bytes,
            [
                0x02, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 0, 0, 0x80, 0x3e, 0, 0, 0, 0xbf, 0, 0,
                0x80, 0x3f, 0, 0, 0x80, 0xbe, 0b1101,
            ]
        );
        for (buttons, expected) in [
            (0b0001, (true, false, false, false)),
            (0b0010, (false, true, false, false)),
            (0b0100, (false, false, true, false)),
            (0b1000, (false, false, false, true)),
        ] {
            bytes[29] = buttons;
            let ClientMessage::Input(frame) = ClientMessage::decode(&bytes).unwrap() else {
                panic!("Input を期待しました");
            };
            assert_eq!(
                (
                    frame.input.jump,
                    frame.input.sprint,
                    frame.fire,
                    frame.input.crouch,
                ),
                expected
            );
            let mut encoded = Vec::new();
            ClientMessage::Input(frame).encode(&mut encoded);
            assert_eq!(encoded, bytes);
        }
    }

    #[test]
    fn rejects_unknown_tags_and_undefined_buttons() {
        assert_eq!(
            ClientMessage::decode(&[0xff]),
            Err(DecodeError::UnknownTag(0xff))
        );
        assert_eq!(
            ServerMessage::decode(&[0xff]),
            Err(DecodeError::UnknownTag(0xff))
        );
        let mut bytes = Vec::new();
        input().encode(&mut bytes);
        bytes[29] |= 0x80;
        assert_eq!(
            ClientMessage::decode(&bytes),
            Err(DecodeError::UndefinedButtons(0x80))
        );
    }

    #[test]
    fn rejects_non_finite_floats() {
        let mut input_bytes = Vec::new();
        input().encode(&mut input_bytes);
        let mut snapshot_bytes = Vec::new();
        ServerMessage::Snapshot(snapshot(1)).encode(&mut snapshot_bytes);

        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for offset in [13, 17, 21, 25] {
                let mut bytes = input_bytes.clone();
                bytes[offset..offset + 4].copy_from_slice(&invalid.to_le_bytes());
                assert_eq!(
                    ClientMessage::decode(&bytes),
                    Err(DecodeError::NonFiniteFloat)
                );
            }
            for offset in [30, 34, 38, 42, 46] {
                let mut bytes = snapshot_bytes.clone();
                bytes[offset..offset + 4].copy_from_slice(&invalid.to_le_bytes());
                assert_eq!(
                    ServerMessage::decode(&bytes),
                    Err(DecodeError::NonFiniteFloat)
                );
            }
        }
    }

    #[test]
    fn rejects_snapshot_count_above_max() {
        let mut bytes = Vec::new();
        ServerMessage::Snapshot(snapshot(17)).encode(&mut bytes);
        assert_eq!(
            ServerMessage::decode(&bytes),
            Err(DecodeError::TooManyPlayers(17))
        );
    }

    #[test]
    fn patches_only_snapshot_ack() {
        let mut snapshot = snapshot(1);
        let mut bytes = Vec::new();
        ServerMessage::Snapshot(snapshot.clone()).encode(&mut bytes);
        let original = bytes.clone();
        let seq = 0x4433_2211;
        let client_time_us = 0x8877_6655_4433_2211;
        patch_snapshot_ack(&mut bytes, seq, client_time_us).unwrap();
        assert_eq!(&bytes[..13], &original[..13]);
        assert_eq!(&bytes[13..17], &seq.to_le_bytes());
        assert_eq!(&bytes[17..25], &client_time_us.to_le_bytes());
        assert_eq!(&bytes[25..], &original[25..]);
        snapshot.ack_input_seq = seq;
        snapshot.ack_client_time_us = client_time_us;
        assert_eq!(
            ServerMessage::decode(&bytes),
            Ok(ServerMessage::Snapshot(snapshot))
        );
    }

    #[test]
    fn rejects_invalid_ack_patch_without_writing() {
        let mut bytes = Vec::new();
        ServerMessage::Snapshot(snapshot(1)).encode(&mut bytes);
        let original = bytes.clone();
        assert_eq!(patch_snapshot_ack(&mut [], 0, 0), Err(DecodeError::Empty));
        for end in 1..bytes.len() {
            assert_eq!(
                patch_snapshot_ack(&mut bytes[..end], 0, 0),
                Err(DecodeError::TooShort)
            );
        }
        assert_eq!(bytes, original);
        bytes[0] = PONG_TAG;
        assert_eq!(
            patch_snapshot_ack(&mut bytes, 0, 0),
            Err(DecodeError::NotSnapshot(PONG_TAG))
        );
        assert_eq!(&bytes[1..], &original[1..]);
    }
}
