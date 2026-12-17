//! 直近3回の得点を試合ごとに保持する。通信対戦では受け取った確定スコアだけを使う。
use super::Opponent;
use crate::weapon::{WeaponKind, armory};

impl Opponent {
    pub(crate) fn labels(self) -> [&'static str; 2] {
        match self {
            Self::Cpu => ["YOU", "CPU"],
            Self::Local => ["P1", "P2"],
            Self::Online => ["YOU", "RIVAL"],
        }
    }
}

#[derive(Default)]
pub(super) struct History {
    scores: [u32; 2],
    lines: String,
}

impl History {
    pub fn text(&self) -> &str {
        &self.lines
    }

    pub fn record(
        &mut self,
        opponent: Opponent,
        seconds: u32,
        scores: [u32; 2],
        weapons: [WeaponKind; 2],
    ) {
        if scores == self.scores {
            return;
        }
        let [left, right] = opponent.labels();
        // 欠番で複数の得点が進んだ場合は、個々の撃破順を補わない。
        let change = match (scores[0] > self.scores[0], scores[1] > self.scores[1]) {
            (true, false) if scores[0] - self.scores[0] == 1 => {
                format!("{left} > {right}   [{}]", armory::name(weapons[0]))
            }
            (false, true) if scores[1] - self.scores[1] == 1 => {
                format!("{right} > {left}   [{}]", armory::name(weapons[1]))
            }
            (true, false) => format!("{left} > {right}"),
            (false, true) => format!("{right} > {left}"),
            // 状態が欠けた場合、両者の得点が同時だったかは断定できない。
            (true, true) => "BOTH".to_owned(),
            (false, false) => return,
        };
        self.scores = scores;
        let mut next = format!(
            "{}:{:02}   {change}   {}-{}",
            seconds / 60,
            seconds % 60,
            scores[0],
            scores[1],
        );
        for previous in self.lines.lines().take(2) {
            next.push('\n');
            next.push_str(previous);
        }
        self.lines = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const KINDS: [WeaponKind; 2] = [WeaponKind::Moth, WeaponKind::Wren];

    #[test]
    fn shows_only_recent_changes_and_preserves_score_order() {
        let mut history = History::default();
        history.record(Opponent::Local, 60, [0, 0], KINDS);
        assert!(history.text().is_empty());
        history.record(Opponent::Local, 59, [1, 0], KINDS);
        history.record(Opponent::Local, 53, [1, 1], KINDS);
        history.record(Opponent::Local, 44, [2, 1], KINDS);
        history.record(Opponent::Local, 40, [2, 1], KINDS);
        history.record(Opponent::Local, 8, [3, 2], KINDS);
        assert_eq!(
            history.text(),
            "0:08   BOTH   3-2\n0:44   P1 > P2   [MOTH]   2-1\n0:53   P2 > P1   [WREN]   1-1"
        );
    }

    #[test]
    fn a_skipped_snapshot_cannot_create_an_invented_sequence() {
        let mut history = History::default();
        history.record(Opponent::Online, 34, [0, 2], KINDS);
        history.record(Opponent::Online, 29, [0, 2], KINDS);
        assert_eq!(history.text(), "0:34   RIVAL > YOU   0-2");
    }
}
