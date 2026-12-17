//! 直近3回の得点を試合ごとに保持する。通信対戦では受け取った確定スコアだけを使う。
use super::Opponent;
use crate::weapon::{WeaponKind, armory};
use edge_shared::duel::team;

impl Opponent {
    pub(crate) fn labels(self) -> [&'static str; 2] {
        match self {
            Self::Cpu => ["YOU", "CPU"],
            Self::CpuTeam => ["BLUE", "ORANGE"],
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
        self.push(seconds, scores, change);
    }

    pub fn teams(
        &mut self,
        seconds: u32,
        scores: [u32; 2],
        players: &[edge_shared::duel::Fighter],
        killers: [Option<usize>; 4],
    ) {
        if scores == self.scores {
            return;
        }
        let delta = std::array::from_fn(|i| scores[i].saturating_sub(self.scores[i]));
        let mut kills = killers
            .into_iter()
            .enumerate()
            .filter_map(|(victim, source)| source.map(|i| (i, victim)));
        let change = match (delta, kills.next(), kills.next()) {
            ([1, 0] | [0, 1], Some((source, victim)), None) if delta[team(source)] == 1 => {
                let labels = ["YOU", "FOE", "ALLY", "FOE"];
                format!(
                    "{} > {}   [{}]",
                    labels[source],
                    labels[victim],
                    armory::name(players[source].loadout)
                )
            }
            ([_, 0], ..) => "BLUE".into(),
            ([0, _], ..) => "ORANGE".into(),
            _ => "BOTH".into(),
        };
        self.push(seconds, scores, change);
    }

    fn push(&mut self, seconds: u32, scores: [u32; 2], change: String) {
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
    fn teams_keep_single_kills_but_do_not_guess_when_more_than_one_was_scored() {
        use edge_shared::{
            duel::{Arena, Duel},
            movement::MoveTuning,
        };
        let game = Duel::squad(
            Arena::Basin,
            &Arena::Basin.site().collision(),
            &MoveTuning::DEFAULT,
        );
        let mut history = History::default();
        history.teams(58, [1, 0], game.fighters(), [None, None, None, Some(2)]);
        history.teams(56, [3, 0], game.fighters(), [None, Some(0), None, None]);
        history.teams(40, [4, 1], game.fighters(), [Some(1), None, None, Some(0)]);
        assert_eq!(
            history.text(),
            "0:40   BOTH   4-1\n0:56   BLUE   3-0\n0:58   ALLY > FOE   [KITE]   1-0"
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
