//! 検証用 WebSocket の接続確認。試合の参加枠は正しい Hello の後でだけ確保する。

use edge_shared::protocol::{ClientMessage, InputFrame, PlayerId, duel::Command};

use super::room::{Layout, Settings};

pub(super) const TIMEOUT_MS: u32 = 10_000;
pub(super) const TIMEOUT: (u16, &str) = (4002, "Hello timeout");
pub(super) const RECONNECT: (u16, &str) = (4002, "Reconnect and send Hello");

#[derive(Debug, Clone, Copy)]
pub(super) enum State {
    Waiting {
        settings: Settings,
        deadline_ms: u64,
    },
    Joined(PlayerId, Layout),
    Unknown,
}

#[derive(Debug, PartialEq)]
pub(super) enum Action {
    Join(Settings),
    Input(PlayerId, InputFrame),
    Duel(PlayerId, Command),
    Ping {
        id: PlayerId,
        seq: u32,
        client_time_us: u64,
    },
    Close(u16, &'static str),
}

impl State {
    pub(super) fn binary(self, bytes: &[u8], now_ms: u64) -> Action {
        if let Self::Joined(id, Layout::Duel(_) | Layout::Squad(_)) = self
            && let Ok(command) = Command::decode(bytes)
        {
            return Action::Duel(id, command);
        }
        self.receive(ClientMessage::decode(bytes).ok(), now_ms)
    }

    pub(super) fn receive(self, message: Option<ClientMessage>, now_ms: u64) -> Action {
        use Action::Close;
        match (self, message) {
            (Self::Unknown, _) => Close(RECONNECT.0, RECONNECT.1),
            // タイマーの実行が遅れた場合も期限を延ばさない。
            (Self::Waiting { deadline_ms, .. }, _) if now_ms >= deadline_ms => {
                Close(TIMEOUT.0, TIMEOUT.1)
            }
            (_, None) => Close(4001, "Invalid binary message"),
            (Self::Waiting { settings, .. }, Some(ClientMessage::Hello { protocol_version }))
                if protocol_version != settings.layout.version() =>
            {
                Close(4000, "Unsupported protocol version")
            }
            (Self::Waiting { settings, .. }, Some(ClientMessage::Hello { .. })) => {
                Action::Join(settings)
            }
            (Self::Waiting { .. }, _) => Close(4002, "Hello required"),
            (Self::Joined(..), Some(ClientMessage::Hello { .. })) => Close(4002, "Duplicate Hello"),
            (
                Self::Joined(_, Layout::Duel(_) | Layout::Squad(_)),
                Some(ClientMessage::Input(_)),
            ) => Close(4001, "Duel input required"),
            (Self::Joined(id, _), Some(ClientMessage::Input(frame))) => Action::Input(id, frame),
            (
                Self::Joined(id, _),
                Some(ClientMessage::Ping {
                    seq,
                    client_time_us,
                }),
            ) => Action::Ping {
                id,
                seq,
                client_time_us,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use edge_shared::{constants::PROTOCOL_VERSION, movement::MoveInput};

    const HELLO: ClientMessage = ClientMessage::Hello {
        protocol_version: PROTOCOL_VERSION,
    };
    const PING: ClientMessage = ClientMessage::Ping {
        seq: 1,
        client_time_us: 50,
    };

    fn waiting() -> State {
        State::Waiting {
            settings: Settings::default(),
            deadline_ms: 10_100,
        }
    }

    fn input() -> InputFrame {
        InputFrame {
            seq: 1,
            client_time_us: 50,
            input: MoveInput::default(),
            fire: false,
        }
    }

    #[test]
    fn only_a_matching_hello_before_the_deadline_can_join() {
        assert_eq!(
            waiting().receive(Some(HELLO), 10_099),
            Action::Join(Settings::default())
        );
        for now in [10_100, 10_101] {
            assert_eq!(
                waiting().receive(Some(HELLO), now),
                Action::Close(4002, "Hello timeout")
            );
        }
        let wrong = ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION.wrapping_add(1),
        };
        assert!(matches!(
            waiting().receive(Some(wrong), 100),
            Action::Close(4000, _)
        ));
        assert!(matches!(
            waiting().receive(None, 100),
            Action::Close(4001, _)
        ));
    }

    #[test]
    fn no_input_or_pong_is_accepted_without_a_confirmed_connection() {
        for state in [waiting(), State::Unknown] {
            for message in [PING, ClientMessage::Input(input())] {
                assert!(matches!(
                    state.receive(Some(message), 100),
                    Action::Close(4002, _)
                ));
            }
        }
        assert!(matches!(
            State::Unknown.receive(Some(HELLO), 1),
            Action::Close(4002, _)
        ));
    }

    #[test]
    fn duel_and_benchmark_use_different_versions_and_inputs() {
        let settings = Settings {
            layout: Layout::Duel(edge_shared::duel::Arena::Basin),
            tick_hz: 60,
            ..Default::default()
        };
        let pending = State::Waiting {
            settings,
            deadline_ms: 100,
        };
        let hello = ClientMessage::Hello {
            protocol_version: edge_shared::protocol::duel::VERSION,
        };
        assert_eq!(pending.receive(Some(hello), 1), Action::Join(settings));
        // v1・v2 は地区 ID を扱えず、v3 は地形が異なる。v4 は伏せ、v5 は武器選択がない。
        for protocol_version in [1, 2, 3, 4, 5] {
            assert!(matches!(
                pending.receive(Some(ClientMessage::Hello { protocol_version }), 1),
                Action::Close(4000, _)
            ));
        }
        assert!(matches!(
            pending.receive(Some(HELLO), 1),
            Action::Close(4000, _)
        ));
        assert!(matches!(
            waiting().receive(Some(hello), 1),
            Action::Close(4000, _)
        ));
        let mut command = Command::default();
        command.sample(Default::default());
        let bytes = command.encode();
        let id = PlayerId(0);
        let joined = State::Joined(id, settings.layout);
        assert_eq!(joined.binary(&bytes, 2), Action::Duel(id, command));
        assert!(matches!(
            joined.receive(Some(ClientMessage::Input(input())), 2),
            Action::Close(4001, _)
        ));
        for state in [
            pending,
            State::Joined(id, Layout::Benchmark),
            State::Unknown,
        ] {
            assert!(matches!(state.binary(&bytes, 2), Action::Close(..)));
        }
    }

    #[test]
    fn confirmed_connections_cannot_repeat_the_handshake() {
        let joined = State::Joined(PlayerId(4), Layout::Benchmark);
        assert!(matches!(
            joined.receive(Some(HELLO), 1),
            Action::Close(4002, _)
        ));
        assert_eq!(
            joined.receive(Some(ClientMessage::Input(input())), 20_000),
            Action::Input(PlayerId(4), input())
        );
        assert_eq!(
            joined.receive(Some(PING), 20_000),
            Action::Ping {
                id: PlayerId(4),
                seq: 1,
                client_time_us: 50
            }
        );
    }
}
