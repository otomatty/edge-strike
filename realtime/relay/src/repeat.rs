//! 短い独立した損失向けに、通常の配信から少し離して最新の状態をもう1度だけ送る。
use std::{future::pending, time::Duration};

use tokio::time::{Instant, sleep_until};
use tokio_tungstenite::tungstenite::Bytes;

const DELAY: Duration = Duration::from_millis(4);
// 60 Hz でも次の定期配信の直前まで古い状態を持ち越さない。
const MAX_AGE: Duration = Duration::from_millis(12);

#[derive(Default)]
pub(super) struct Repeat(Option<(Instant, Bytes)>);

impl Repeat {
    pub fn replace(&mut self, now: Instant, frame: Bytes, accepted: bool) {
        // 新しい状態の送信枠が足りなかったときは、前の分も含めて追加送信をやめる。
        self.0 = accepted.then_some((now, frame));
    }

    pub async fn wait(&self) {
        match &self.0 {
            Some((at, _)) => sleep_until(*at + DELAY).await,
            None => pending().await,
        }
    }

    pub fn take(&mut self, now: Instant) -> Option<Bytes> {
        let (at, frame) = self.0.take()?;
        (now.saturating_duration_since(at) < MAX_AGE).then_some(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use futures_util::FutureExt;
    use tokio::time::advance;

    #[tokio::test(start_paused = true)]
    async fn copy_is_due_once_after_the_delay() {
        let mut repeat = Repeat::default();
        let at = Instant::now();
        repeat.replace(at, Bytes::from_static(b"copy"), true);
        advance(DELAY - Duration::from_millis(1)).await;
        assert!(repeat.wait().now_or_never().is_none());
        repeat.wait().await;
        let now = Instant::now();
        assert!((DELAY..MAX_AGE).contains(&(now - at)));
        assert_eq!(repeat.take(now).unwrap(), &b"copy"[..]);
        assert!(repeat.wait().now_or_never().is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn late_wakeup_discards_the_copy() {
        let mut repeat = Repeat::default();
        repeat.replace(Instant::now(), Bytes::from_static(b"late"), true);
        advance(MAX_AGE).await;
        repeat.wait().await;
        assert!(repeat.take(Instant::now()).is_none());
        assert!(repeat.wait().now_or_never().is_none());
    }

    #[test]
    fn only_the_latest_accepted_state_is_sent_once() {
        let start = Instant::now();
        let mut repeat = Repeat::default();
        repeat.replace(start, Bytes::from_static(b"old"), true);
        repeat.replace(
            start + Duration::from_millis(1),
            Bytes::from_static(b"new"),
            true,
        );
        assert_eq!(repeat.take(start + DELAY * 2).unwrap(), &b"new"[..]);
        assert!(repeat.take(start + DELAY * 2).is_none());
        repeat.replace(start, Bytes::from_static(b"old"), true);
        repeat.replace(start, Bytes::from_static(b"full"), false);
        assert!(repeat.take(start + DELAY).is_none());
    }
}
