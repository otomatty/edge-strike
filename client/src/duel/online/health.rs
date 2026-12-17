//! 実際の試合経路に短い Ping を流し、描画と切り離して応答時間を測る。
use edge_shared::protocol::ClientMessage;
use tokio::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct LinkStats {
    /// 直近に届いた Ping の往復時間。最後の応答が古ければ表示しない。
    pub rtt_ms: Option<u32>,
    /// 送信枠の不足で古い入力を破棄した累計。ネットワークの損失率とは独立。
    pub skipped: u32,
    update: Instant,
    sample: Option<Instant>,
}

impl LinkStats {
    pub fn stalled(self) -> bool {
        self.update.elapsed() >= Duration::from_millis(300)
    }

    pub(super) fn current(mut self, now: Instant) -> Self {
        if self
            .sample
            .is_none_or(|at| now.saturating_duration_since(at) > Duration::from_secs(3))
        {
            self.rtt_ms = None;
        }
        self
    }
}

pub(super) struct Probe {
    start: Instant,
    seq: u32,
    pending: Option<(u32, u64, Instant)>,
    stats: LinkStats,
}

impl Probe {
    pub fn new(now: Instant) -> Self {
        Self {
            start: now,
            seq: 0,
            pending: None,
            stats: LinkStats {
                rtt_ms: None,
                skipped: 0,
                update: now,
                sample: None,
            },
        }
    }

    pub fn ping(&mut self, now: Instant) -> Vec<u8> {
        self.seq = self.seq.wrapping_add(1);
        let client_time_us = now.saturating_duration_since(self.start).as_micros() as u64;
        self.pending = Some((self.seq, client_time_us, now));
        let mut bytes = Vec::new();
        ClientMessage::Ping {
            seq: self.seq,
            client_time_us,
        }
        .encode(&mut bytes);
        bytes
    }

    pub fn pong(&mut self, seq: u32, stamp: u64, now: Instant) {
        let Some((expected, sent, at)) = self.pending else {
            return;
        };
        if (seq, stamp) != (expected, sent) {
            return;
        }
        self.pending = None;
        let ms = now
            .saturating_duration_since(at)
            .as_millis()
            .min(u128::from(u32::MAX));
        self.stats.rtt_ms = Some(ms as u32);
        self.stats.sample = Some(now);
    }

    pub fn skipped(&mut self) {
        self.stats.skipped = self.stats.skipped.saturating_add(1);
    }

    pub fn frame(&mut self, now: Instant) -> LinkStats {
        self.stats.update = now;
        self.stats.current(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_duplicate_or_mismatched_pong_never_replaces_the_measurement() {
        let now = Instant::now();
        let mut probe = Probe::new(now);
        probe.ping(now);
        let later = now + Duration::from_secs(1);
        let ping = probe.ping(later);
        assert_eq!(
            ClientMessage::decode(&ping).unwrap(),
            ClientMessage::Ping {
                seq: 2,
                client_time_us: 1_000_000
            }
        );
        let got = later + Duration::from_millis(42);
        probe.pong(1, 0, got);
        probe.pong(2, 1, got);
        assert_eq!(probe.frame(got).rtt_ms, None);
        probe.skipped();
        probe.pong(2, 1_000_000, got);
        probe.pong(2, 1_000_000, got + Duration::from_millis(12));
        assert_eq!(probe.frame(got).rtt_ms, Some(42));
        assert_eq!(probe.frame(got).skipped, 1);
        assert_eq!(probe.frame(got + Duration::from_secs(4)).rtt_ms, None);
    }
}
