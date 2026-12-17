//! 入室時に決まった形式だけを中継する。異なる試合の入力や状態は通さない。
use anyhow::{Result, bail};
use edge_shared::{
    constants::{MAX_PLAYERS, PROTOCOL_VERSION, TICK_RATES_HZ},
    duel::TICKS_PER_SECOND,
    protocol::{ClientMessage, ServerMessage, duel},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Benchmark,
    Duel,
    Squad,
}

impl Mode {
    pub fn hello(bytes: &[u8]) -> Result<Self> {
        match ClientMessage::decode(bytes)? {
            ClientMessage::Hello {
                protocol_version: PROTOCOL_VERSION,
            } => Ok(Self::Benchmark),
            ClientMessage::Hello {
                protocol_version: duel::VERSION,
            } => Ok(Self::Duel),
            ClientMessage::Hello {
                protocol_version: duel::SQUAD_VERSION,
            } => Ok(Self::Squad),
            _ => bail!("対応するバージョンの Hello が必要です"),
        }
    }

    pub fn valid_welcome(self, bytes: &[u8]) -> bool {
        let Ok(ServerMessage::Welcome {
            protocol_version,
            player_id,
            tick_hz,
            max_players,
        }) = ServerMessage::decode(bytes)
        else {
            return false;
        };
        player_id.0 < u16::from(max_players)
            && match self {
                Self::Benchmark => {
                    protocol_version == PROTOCOL_VERSION
                        && (1..=MAX_PLAYERS).contains(&usize::from(max_players))
                        && TICK_RATES_HZ.contains(&u32::from(tick_hz))
                }
                Self::Squad => {
                    protocol_version == duel::SQUAD_VERSION
                        && max_players == 4
                        && u32::from(tick_hz) == TICKS_PER_SECOND
                }
                Self::Duel => {
                    protocol_version == duel::VERSION
                        && max_players == 2
                        && u32::from(tick_hz) == TICKS_PER_SECOND
                }
            }
    }

    pub fn input_seq(self, bytes: &[u8]) -> Result<Option<u32>> {
        if self != Self::Benchmark && bytes.len() == duel::COMMAND_LEN {
            return Ok(Some(duel::Command::decode(bytes)?.seq));
        }
        match ClientMessage::decode(bytes)? {
            ClientMessage::Input(frame) if self == Self::Benchmark => Ok(Some(frame.seq)),
            ClientMessage::Ping { .. } => Ok(None),
            _ => bail!("試合形式に合わない入力です"),
        }
    }

    pub fn state_tick(self, bytes: &[u8]) -> Result<Option<u32>> {
        if (self == Self::Duel && bytes.len() == duel::STATE_LEN)
            || (self == Self::Squad && bytes.len() == duel::SQUAD_STATE_LEN)
        {
            return Ok(Some(duel::State::decode(bytes)?.tick));
        }
        match ServerMessage::decode(bytes)? {
            ServerMessage::Snapshot(frame) if self == Self::Benchmark => Ok(Some(frame.tick)),
            ServerMessage::Pong { .. } => Ok(None),
            _ => bail!("試合形式に合わない配信です"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use edge_shared::protocol::PlayerId;

    #[test]
    fn squad_requires_matching_hello_capacity_and_seat() {
        let mut hello = Vec::new();
        ClientMessage::Hello {
            protocol_version: duel::SQUAD_VERSION,
        }
        .encode(&mut hello);
        assert_eq!(Mode::hello(&hello).unwrap(), Mode::Squad);
        for (version, limit, seat, ok) in [
            (duel::SQUAD_VERSION, 4, 3, true),
            (duel::VERSION, 4, 0, false),
            (duel::SQUAD_VERSION, 2, 0, false),
            (duel::SQUAD_VERSION, 4, 4, false),
        ] {
            let mut bytes = Vec::new();
            ServerMessage::Welcome {
                protocol_version: version,
                player_id: PlayerId(seat),
                tick_hz: 60,
                max_players: limit,
            }
            .encode(&mut bytes);
            assert_eq!(Mode::Squad.valid_welcome(&bytes), ok);
            assert!(!Mode::Duel.valid_welcome(&bytes));
        }
    }

    #[test]
    fn duel_does_not_accept_a_benchmark_welcome_or_other_room_sizes() {
        for (protocol_version, tick_hz, max_players, id, expected) in [
            (duel::VERSION, 60, 2, 1, true),
            (PROTOCOL_VERSION, 60, 2, 0, false),
            (3, 60, 2, 0, false), // 同じ地区名で旧地形を使う対戦サーバー。
            (duel::VERSION, 30, 2, 0, false),
            (duel::VERSION, 60, 8, 0, false),
            (duel::VERSION, 60, 2, 2, false),
        ] {
            let mut bytes = Vec::new();
            ServerMessage::Welcome {
                protocol_version,
                player_id: PlayerId(id),
                tick_hz,
                max_players,
            }
            .encode(&mut bytes);
            assert_eq!(Mode::Duel.valid_welcome(&bytes), expected);
        }
        let mut command = duel::Command::default();
        command.sample(Default::default());
        assert_eq!(Mode::Duel.input_seq(&command.encode()).unwrap(), Some(1));
        assert!(Mode::Benchmark.input_seq(&command.encode()).is_err());
    }
}
