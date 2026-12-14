//! 部屋の稼働時間と受信件数を終了時に1行だけ出す。利用者や部屋の識別子は含めない。

#[derive(Default)]
pub(super) struct Usage {
    started_ms: Option<u64>,
    connections: u64,
    restored: u64,
    messages: u64,
}

impl Usage {
    pub(super) fn join(&mut self, now_ms: u64, restored: bool) {
        self.started_ms.get_or_insert(now_ms);
        if restored {
            self.restored += 1;
        } else {
            self.connections += 1;
        }
    }

    pub(super) fn receive(&mut self) {
        self.messages += 1;
    }

    pub(super) fn finish(&mut self, now_ms: u64, inputs: u64) -> String {
        // 復元を含む場合、再起動前の件数は不明。接続作成とは分けて記録する。
        let session = std::mem::take(self);
        let elapsed = now_ms.saturating_sub(session.started_ms.unwrap_or(now_ms));
        format!(
            "room_usage active_ms={elapsed} connections={} restored={} messages={} inputs={inputs}",
            session.connections, session.restored, session.messages,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_once_from_first_join_and_resets_on_last_exit() {
        let mut usage = Usage::default();
        usage.join(100, false);
        usage.join(200, false);
        for _ in 0..24 {
            usage.receive();
        }
        assert_eq!(
            usage.finish(600_100, 20),
            "room_usage active_ms=600000 connections=2 restored=0 messages=24 inputs=20"
        );
        usage.join(700_000, false);
        assert_eq!(
            usage.finish(700_007, 0),
            "room_usage active_ms=7 connections=1 restored=0 messages=0 inputs=0"
        );
    }

    #[test]
    fn restored_sessions_are_identifiable_and_not_counted_as_new_connections() {
        let mut usage = Usage::default();
        usage.join(1_000, true);
        usage.receive();
        assert_eq!(
            usage.finish(980, 0),
            "room_usage active_ms=0 connections=0 restored=1 messages=1 inputs=0"
        );
    }
}
