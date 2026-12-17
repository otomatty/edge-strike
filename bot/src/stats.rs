use std::{cmp::Reverse, collections::HashMap, time::Duration};

use crate::{
    Args,
    cost::{Sfu, Usage},
    record::{Kind, Record},
    session::Traffic,
};

#[derive(Default)]
pub(crate) struct Samples {
    connected: Vec<(u32, u8)>,
    timings: Vec<Timing>,
}

enum Timing {
    Snapshot {
        t: Duration,
        bot: u32,
        gap: Option<u32>,
        interval: Option<Duration>,
        ack_delay: Option<Duration>,
        server_time_ms: u64,
    },
    Pong {
        t: Duration,
        rtt: Duration,
    },
    BoundaryGap(ReceiveGap),
}

impl Samples {
    pub(crate) fn add(&mut self, record: Record) {
        match record.kind {
            Kind::Connected { tick_hz, .. } => self.connected.push((record.bot, tick_hz)),
            Kind::Snapshot {
                gap,
                interval,
                ack_delay,
                server_time_ms,
                ..
            } => self.timings.push(Timing::Snapshot {
                t: record.t,
                bot: record.bot,
                gap,
                interval,
                ack_delay,
                server_time_ms,
            }),
            Kind::Pong { rtt: Some(rtt), .. } => {
                self.timings.push(Timing::Pong { t: record.t, rtt })
            }
            Kind::GapAtStart { interval, .. } => {
                self.timings.push(Timing::BoundaryGap(ReceiveGap {
                    interval,
                    t: record.t,
                    bot: record.bot,
                    kind: GapKind::AtStart,
                }))
            }
            Kind::GapAtEnd { interval, .. } => self.timings.push(Timing::BoundaryGap(ReceiveGap {
                interval,
                t: record.t,
                bot: record.bot,
                kind: GapKind::AtEnd,
            })),
            _ => {}
        }
    }
}

pub(crate) struct Summary {
    connected: Vec<(u32, u8)>,
    interval: Vec<Duration>,
    rtt: Vec<Duration>,
    ack_delay: Vec<Duration>,
    slow: SlowIntervals,
    longest: Option<ReceiveGap>,
    stalls: u64,
    stalls_at_end: u64,
    snapshots: u64,
    measured_snapshots: u64,
    tick_gaps: u64,
    skipped_ticks: u64,
    worst_interval_p99: Option<(u32, Duration)>,
    bots_without_intervals: usize,
    bots_without_snapshots: usize,
    fewest_snapshots: Option<(u32, u64)>,
}

#[derive(Default)]
struct BotSamples {
    last_server_time_ms: Option<u64>,
    snapshots: u64,
    intervals: Vec<Duration>,
}

// #3 の受信間隔の目安。試合の両端を含める --stall-ms とは別に集計する。
const INTERVAL_TARGET: Duration = Duration::from_millis(50);
// 差は u32 の折り返しを含む。半周以上の差は欠番に数えない。
const FORWARD_SKIP: std::ops::Range<u32> = 2..(1 << 31);

#[derive(Default, Debug, PartialEq, Eq)]
struct SlowIntervals {
    skipped: u64,
    server_over: u64,
    server_within: u64,
    unknown: u64,
}

impl SlowIntervals {
    fn observe(&mut self, interval: Duration, gap: Option<u32>, server_ms: Option<u64>) {
        if interval <= INTERVAL_TARGET {
            return;
        }
        // 欠番をまたいだ時刻差は、連続する2回の配信間隔と比較できない。
        match (gap, server_ms) {
            (Some(1), Some(ms)) if Duration::from_millis(ms) > INTERVAL_TARGET => {
                self.server_over += 1
            }
            (Some(1), Some(_)) => self.server_within += 1,
            (Some(delta), _) if FORWARD_SKIP.contains(&delta) => self.skipped += 1,
            _ => self.unknown += 1,
        }
    }

    fn print(&self, count: usize) {
        if count > 0 {
            println!(
                "{} ms 超の受信間隔 {} / {count} 件（欠番あり {}、連番でサーバー時刻差も超過 {}、連番で時刻差は基準内 {}、比較不能 {}）",
                INTERVAL_TARGET.as_millis(),
                self.skipped + self.server_over + self.server_within + self.unknown,
                self.skipped,
                self.server_over,
                self.server_within,
                self.unknown,
            );
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ReceiveGap {
    interval: Duration,
    t: Duration,
    bot: u32,
    kind: GapKind,
}

#[derive(Debug, PartialEq, Eq)]
enum GapKind {
    BetweenSnapshots,
    AtStart,
    AtEnd,
}

impl Summary {
    pub(crate) fn new(samples: Samples, start: Duration, args: &Args) -> Self {
        let mut summary = Self {
            connected: samples.connected,
            interval: Vec::new(),
            rtt: Vec::new(),
            ack_delay: Vec::new(),
            slow: SlowIntervals::default(),
            longest: None,
            stalls: 0,
            stalls_at_end: 0,
            snapshots: 0,
            measured_snapshots: 0,
            tick_gaps: 0,
            skipped_ticks: 0,
            worst_interval_p99: None,
            bots_without_intervals: 0,
            bots_without_snapshots: 0,
            fewest_snapshots: None,
        };
        let mut by_bot: HashMap<_, BotSamples> = summary
            .connected
            .iter()
            .map(|&(bot, _)| (bot, BotSamples::default()))
            .collect();
        let cutoff = start.saturating_add(Duration::from_secs(args.warmup_secs));
        let stall_threshold = Duration::from_millis(args.stall_ms);
        for sample in samples.timings {
            match sample {
                Timing::Snapshot {
                    t,
                    bot,
                    gap,
                    interval,
                    ack_delay,
                    server_time_ms,
                } => {
                    summary.snapshots += 1;
                    // ウォームアップをまたぐ区間にも、同じボットの直前の時刻を使う。
                    let server_ms = by_bot
                        .get_mut(&bot)
                        .and_then(|samples| samples.last_server_time_ms.replace(server_time_ms))
                        .and_then(|previous| server_time_ms.checked_sub(previous));
                    if t < cutoff {
                        continue;
                    }
                    summary.measured_snapshots += 1;
                    summary.tick_gaps += u64::from(gap.is_some_and(|value| value != 1));
                    if let Some(gap) = gap.filter(|gap| FORWARD_SKIP.contains(gap)) {
                        summary.skipped_ticks += u64::from(gap - 1);
                    }
                    summary.ack_delay.extend(ack_delay);
                    if let Some(samples) = by_bot.get_mut(&bot) {
                        samples.snapshots += 1;
                        samples.intervals.extend(interval);
                    }
                    if let Some(interval) = interval {
                        summary.interval.push(interval);
                        summary.slow.observe(interval, gap, server_ms);
                        summary.add_gap(
                            ReceiveGap {
                                interval,
                                t,
                                bot,
                                kind: GapKind::BetweenSnapshots,
                            },
                            stall_threshold,
                        );
                    }
                }
                Timing::Pong { t, rtt } if t >= cutoff => summary.rtt.push(rtt),
                Timing::BoundaryGap(gap) if gap.t >= cutoff => {
                    summary.add_gap(gap, stall_threshold);
                }
                Timing::Pong { .. } | Timing::BoundaryGap(_) => {}
            }
        }
        summary.fewest_snapshots = by_bot
            .iter()
            .map(|(&bot, samples)| (bot, samples.snapshots))
            .min_by_key(|&(bot, count)| (count, bot));
        summary.bots_without_snapshots = by_bot
            .values()
            .filter(|b| b.last_server_time_ms.is_none())
            .count();
        summary.bots_without_intervals = by_bot
            .values()
            .filter(|samples| samples.intervals.is_empty())
            .count();
        summary.worst_interval_p99 = by_bot
            .into_iter()
            .filter_map(|(bot, mut samples)| {
                samples.intervals.sort_unstable();
                percentile(&samples.intervals, 99).map(|p99| (bot, p99))
            })
            .max_by_key(|&(bot, p99)| (p99, Reverse(bot)));
        summary
    }

    fn add_gap(&mut self, gap: ReceiveGap, stall_threshold: Duration) {
        if gap.interval > stall_threshold {
            self.stalls += 1;
            self.stalls_at_end += u64::from(gap.kind == GapKind::AtEnd);
        }
        if self.longest.as_ref().is_none_or(|longest| {
            gap.interval > longest.interval
                || (gap.interval == longest.interval && (gap.t, gap.bot) < (longest.t, longest.bot))
        }) {
            self.longest = Some(gap);
        }
    }

    pub(crate) fn succeeded(&self, args: &Args, traffic: &Traffic) -> bool {
        self.connected.len() == args.players as usize
            && traffic.interrupted == 0
            && self.bots_without_snapshots == 0
            && self.snapshots != 0
    }

    pub(crate) fn print(mut self, args: &Args, traffic: &Traffic) {
        if args.transport == crate::Transport::Realtime {
            println!(
                "DO 料金の試算はボットの送信数を基準とし、途中の欠落や SFU と中継の料金は含みません。"
            );
        }
        if self.bots_without_snapshots > 0 {
            println!(
                "接続後に Snapshot が届かなかったボット {} 体",
                self.bots_without_snapshots
            );
        }
        println!("ウォームアップ後の集計 (ミリ秒)");
        println!("指標 | 件数 | 平均 | 中央値 | p95 | p99 | 最大");
        print_metric("受信間隔", &mut self.interval);
        print_metric("往復遅延", &mut self.rtt);
        print_metric("入力の反映までの時間", &mut self.ack_delay);
        self.slow.print(self.interval.len());
        if let Some(ReceiveGap {
            interval,
            t,
            bot,
            ref kind,
        }) = self.longest
        {
            let suffix = match kind {
                GapKind::BetweenSnapshots => "",
                GapKind::AtStart => " (計測の開始から受信なし)",
                GapKind::AtEnd => " (計測の終わりまで受信なし)",
            };
            println!(
                "最長の受信間隔 {:.2} ms (ボット {bot}、開始後 {:.2} ms 時点){suffix}",
                ms(interval),
                ms(t)
            );
        } else {
            println!("最長の受信間隔 —");
        }
        println!("{} ms を超えた停止 {} 回", args.stall_ms, self.stalls);
        println!(
            "計測の終わりまで受信が止まっていたボット {} 体 ({} ms 超)",
            self.stalls_at_end, args.stall_ms
        );
        let connected = self.connected.len();
        let measured_secs = args.duration_secs.saturating_sub(args.warmup_secs);
        print_snapshots(
            "ウォームアップ後",
            self.measured_snapshots,
            args.tick_hz,
            measured_secs,
            connected,
        );
        self.print_worst_bots(args.tick_hz, measured_secs);
        println!(
            "ティック番号の差が 1 以外だった回数 {} (飛んだティック数の合計 {})",
            self.tick_gaps, self.skipped_ticks
        );
        print_snapshots(
            "計測全体",
            self.snapshots,
            args.tick_hz,
            args.duration_secs,
            connected,
        );

        println!(
            "送信 入力 {} 件、ping {} 件、Hello {} 件、計 {} バイト",
            traffic.inputs, traffic.pings, traffic.hello, traffic.sent_bytes
        );
        if traffic.pings == 0 {
            println!("Ping 送信 0 件");
        } else {
            let loss = 100.0 * traffic.ping_timeouts as f64 / traffic.pings as f64;
            println!(
                "Ping 送信 {} 件、期限内 ({} ms) の応答 {} 件、未応答 {} 件 ({loss:.2}%、うち期限後に届いた応答 {} 件)",
                traffic.pings,
                args.ping_timeout_ms,
                traffic.pongs_on_time,
                traffic.ping_timeouts,
                traffic.pongs_late
            );
        }
        println!(
            "受信 {} 件、{} バイト",
            traffic.received, traffic.received_bytes
        );
        if traffic.discarded_state_bytes > 0 {
            println!(
                "受信件数に含めない重複・旧状態 {} バイト（SFU 送出量には加算）",
                traffic.discarded_state_bytes
            );
        }
        let usage = Usage::new(connected, traffic);
        let requests = usage.requests();
        println!(
            "DO リクエスト数の見積もり {requests:.2} 件 (受信 20 件を 1 リクエストと数える。出典は docs/measurement.md)"
        );

        self.connected.sort_unstable();
        for &(bot, tick_hz) in &self.connected {
            if u32::from(tick_hz) != args.tick_hz {
                println!(
                    "警告 ボット {bot} のティックレートは {tick_hz} Hz (要求 {} Hz)",
                    args.tick_hz
                );
            }
        }
        let failed = args.players as usize - connected;
        let interrupted = traffic.interrupted;
        println!("接続成功 {connected} 体、接続失敗 {failed} 体、途中切断 {interrupted} 体");
        if self.succeeded(args, traffic) {
            println!("判定 成功 (全 {connected} 体が接続し、途中切断なし)");
            if args.estimate_cost {
                usage.print_estimate();
                if args.transport == crate::Transport::Realtime {
                    if let Some(sfu) = Sfu::new(connected, traffic) {
                        sfu.print_estimate();
                    } else {
                        println!("通信量と接続数が一致しないため SFU の試算を省略します");
                    }
                }
            }
        } else {
            let snapshots = if self.snapshots == 0 {
                "、Snapshot 0 件"
            } else {
                ""
            };
            println!("判定 失敗 (接続失敗 {failed} 体、途中切断 {interrupted} 体{snapshots})");
            if args.estimate_cost {
                println!("失敗した計測のため月額の試算を省略します");
            }
        }
        println!("CSV {}", args.out.display());
    }

    fn print_worst_bots(&self, tick_hz: u32, seconds: u64) {
        let interval = self.worst_interval_p99.map_or_else(
            || "—".into(),
            |(bot, p99)| format!("{:.2} ms (ボット {bot})", ms(p99)),
        );
        let missing = if self.bots_without_intervals == 0 {
            String::new()
        } else {
            format!(" (標本なし {} 体)", self.bots_without_intervals)
        };
        println!("ボットごとの受信間隔 p99 の最悪値 {interval}{missing}");

        if let Some((bot, rate)) = self.worst_snapshot_rate(tick_hz, seconds) {
            println!(
                "ボットごとの Snapshot 受信率の最悪値 {rate:.2}% (ボット {bot}、ウォームアップ後、名目 {tick_hz} Hz × {seconds} 秒)"
            );
        } else {
            println!("ボットごとの Snapshot 受信率の最悪値 —");
        }
    }

    fn worst_snapshot_rate(&self, tick_hz: u32, seconds: u64) -> Option<(u32, f64)> {
        let expected = u128::from(tick_hz) * u128::from(seconds);
        let (bot, count) = self.fewest_snapshots.filter(|_| expected != 0)?;
        Some((bot, 100.0 * count as f64 / expected as f64))
    }
}

// 昇順に並べた標本の ceil(p × n) 番目を返す。
fn percentile(sorted: &[Duration], percent: usize) -> Option<Duration> {
    if sorted.is_empty() {
        return None;
    }
    let rank = (percent * sorted.len()).div_ceil(100);
    Some(sorted[rank - 1])
}

fn print_metric(name: &str, values: &mut [Duration]) {
    values.sort_unstable();
    let mean = (!values.is_empty())
        .then(|| values.iter().map(|&value| ms(value)).sum::<f64>() / values.len() as f64);
    let [mean, median, p95, p99, max] = [
        mean,
        percentile(values, 50).map(ms),
        percentile(values, 95).map(ms),
        percentile(values, 99).map(ms),
        values.last().copied().map(ms),
    ]
    .map(|value| value.map_or_else(|| "—".into(), |value| format!("{value:.2}")));
    println!(
        "{name} | {} | {mean} | {median} | {p95} | {p99} | {max}",
        values.len()
    );
}

fn print_snapshots(label: &str, count: u64, tick_hz: u32, seconds: u64, connected: usize) {
    let expected = u128::from(tick_hz) * u128::from(seconds) * connected as u128;
    let ratio = if expected == 0 {
        "—".into()
    } else {
        format!("{:.2}%", 100.0 * count as f64 / expected as f64)
    };
    println!(
        "Snapshot ({label}) {count} 件 / 期待 {expected} 件 ({ratio}、名目 {tick_hz} Hz × {seconds} 秒 × {connected} 体)"
    );
}

fn ms(value: Duration) -> f64 {
    value.as_secs_f64() * 1000.0
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;

    #[test]
    fn nearest_rank_percentiles() {
        for percent in [50, 95, 99, 100] {
            assert_eq!(percentile(&[], percent), None);
            assert_eq!(
                percentile(&[Duration::from_millis(7)], percent),
                Some(Duration::from_millis(7))
            );
        }
        let values: Vec<_> = (1..=100).map(Duration::from_millis).collect();
        for percent in [50, 95, 99, 100] {
            assert_eq!(
                percentile(&values, percent),
                Some(Duration::from_millis(percent as u64))
            );
        }
        assert_eq!(values.last(), Some(&Duration::from_millis(100)));
        assert_eq!(percentile(&values[..2], 50), Some(Duration::from_millis(1)));
    }

    fn snapshot(bot: u32, t_ms: u64, interval_ms: u64, gap: u32) -> Timing {
        Timing::Snapshot {
            t: Duration::from_millis(t_ms),
            bot,
            gap: Some(gap),
            interval: Some(Duration::from_millis(interval_ms)),
            ack_delay: None,
            server_time_ms: t_ms,
        }
    }

    #[test]
    fn slow_intervals_compare_each_bots_own_server_clock_across_warmup() {
        let mut samples = Samples {
            connected: vec![(0, 30), (1, 30)],
            ..Default::default()
        };
        for (bot, received_ms, server_time_ms, interval, gap) in [
            (0, 880, 4000, 80, 1),
            (1, 940, 1000, 80, 1),
            (0, 1000, 4050, 120, 1),
            (1, 1010, 1051, 70, 1),
            (0, 1050, 4102, 50, 1),
            (1, 1110, 1200, 100, 4),
            (0, 1120, 4101, 70, 1),
        ] {
            samples.timings.push(Timing::Snapshot {
                bot,
                t: Duration::from_millis(received_ms),
                gap: Some(gap),
                interval: Some(Duration::from_millis(interval)),
                ack_delay: None,
                server_time_ms,
            });
        }
        let args = Args::parse_from(["edge-bot", "--stall-ms", "100"]);
        let summary = Summary::new(samples, Duration::ZERO, &args);
        assert_eq!(summary.interval.len(), 5);
        assert_eq!(summary.stalls, 1);
        assert_eq!(summary.skipped_ticks, 3);
        assert_eq!(
            summary.slow,
            SlowIntervals {
                skipped: 1,
                server_over: 1,
                server_within: 1,
                unknown: 1,
            }
        );
    }

    #[test]
    fn slow_intervals_do_not_treat_invalid_ticks_as_loss() {
        let mut slow = SlowIntervals::default();
        let late = INTERVAL_TARGET + Duration::from_nanos(1);
        for gap in [None, Some(0), Some(1 << 31), Some(u32::MAX)] {
            slow.observe(late, gap, Some(10));
        }
        slow.observe(late, Some(1), None);
        assert_eq!(
            slow,
            SlowIntervals {
                unknown: 5,
                ..Default::default()
            }
        );
    }

    #[test]
    fn success_requires_each_player_to_receive_a_snapshot() {
        let args = Args::parse_from(["edge-bot", "--players", "2"]);
        for (connected, interrupted, snapshots, expected) in [
            (2, 0, 2, true),
            (2, 0, 1, false),
            (1, 0, 1, false),
            (2, 1, 1, false),
            (2, 0, 0, false),
        ] {
            let samples = Samples {
                connected: (0..connected).map(|bot| (bot, 30)).collect(),
                timings: (0..snapshots)
                    .map(|bot| snapshot(bot, 500, 33, 1))
                    .collect(),
            };
            let traffic = Traffic {
                interrupted,
                ..Traffic::default()
            };
            let summary = Summary::new(samples, Duration::ZERO, &args);
            assert_eq!(
                summary.succeeded(&args, &traffic),
                expected,
                "接続 {connected} 体、途中切断 {interrupted} 体、Snapshot {snapshots} 件"
            );
        }
    }

    #[test]
    fn worst_bots_use_only_connected_bots_and_post_warmup_samples() {
        let args = Args::parse_from(["edge-bot"]);
        let samples = Samples {
            connected: vec![(0, 30), (1, 30)],
            timings: vec![
                snapshot(1, 900, 500, 1),
                snapshot(0, 1000, 33, 1),
                snapshot(1, 1100, 48, 1),
                snapshot(0, 1200, 40, 1),
                snapshot(2, 1300, 700, 1),
            ],
        };
        let summary = Summary::new(samples, Duration::ZERO, &args);
        assert_eq!(
            summary.worst_interval_p99,
            Some((1, Duration::from_millis(48)))
        );
        let (bot, rate) = summary
            .worst_snapshot_rate(30, 9)
            .expect("受信率の最悪値がある");
        assert_eq!(bot, 1);
        assert_eq!(format!("{rate:.2}%"), "0.37%");
        assert_eq!(summary.worst_snapshot_rate(30, 0), None);
        assert_eq!(summary.bots_without_intervals, 0);
    }

    #[test]
    fn connected_bot_without_snapshots_has_zero_reception_and_no_percentile() {
        let args = Args::parse_from(["edge-bot"]);
        let samples = Samples {
            connected: vec![(0, 30), (1, 30)],
            timings: vec![snapshot(0, 1000, 33, 1), snapshot(1, 900, 500, 1)],
        };
        let summary = Summary::new(samples, Duration::ZERO, &args);
        assert_eq!(summary.worst_snapshot_rate(30, 9), Some((1, 0.0)));
        assert_eq!(
            summary.worst_interval_p99,
            Some((0, Duration::from_millis(33)))
        );
        assert_eq!(summary.bots_without_intervals, 1);
    }

    #[test]
    fn worst_bots_with_equal_values_prefer_the_lower_number() {
        let args = Args::parse_from(["edge-bot"]);
        let samples = Samples {
            connected: vec![(1, 30), (0, 30)],
            timings: vec![snapshot(1, 1000, 33, 1), snapshot(0, 1000, 33, 1)],
        };
        let summary = Summary::new(samples, Duration::ZERO, &args);
        assert_eq!(summary.fewest_snapshots, Some((0, 1)));
        assert_eq!(
            summary.worst_interval_p99,
            Some((0, Duration::from_millis(33)))
        );
    }

    #[test]
    fn skipped_ticks_exclude_backward_ticks_and_warmup() {
        let args = Args::parse_from(["edge-bot"]);
        let samples = Samples {
            timings: vec![
                snapshot(0, 900, 33, 10),
                snapshot(0, 1000, 33, 1),
                snapshot(0, 1100, 33, 3),
                snapshot(0, 1200, 33, 0),
                snapshot(0, 1300, 33, u32::MAX),
            ],
            ..Samples::default()
        };
        let summary = Summary::new(samples, Duration::ZERO, &args);
        assert_eq!(summary.tick_gaps, 3);
        assert_eq!(summary.skipped_ticks, 2);
    }

    #[test]
    fn summary_excludes_warmup_and_counts_only_intervals_above_stall_threshold() {
        let args = Args::parse_from(["edge-bot"]);
        let start = Duration::from_secs(2);
        let mut samples = Samples::default();
        samples.add(Record {
            t: start,
            bot: 0,
            player_id: None,
            kind: Kind::Connected {
                tick_hz: 30,
                rtt: Duration::from_millis(10),
            },
        });
        for (bot, time_ms, interval_ms, gap) in
            [(0, 2500, 500, 2), (0, 3000, 200, 1), (1, 3250, 250, 0)]
        {
            let t = Duration::from_millis(time_ms);
            samples.add(Record {
                t,
                bot,
                player_id: None,
                kind: Kind::Snapshot {
                    tick: 2,
                    gap: Some(gap),
                    interval: Some(Duration::from_millis(interval_ms)),
                    ack_delay: Some(Duration::from_millis(10)),
                    bytes: 28,
                    players: 0,
                    hits: 0,
                    seq: 0,
                    server_time_ms: 0,
                },
            });
            samples.add(Record {
                t,
                bot,
                player_id: None,
                kind: Kind::Pong {
                    rtt: Some(Duration::from_millis(5)),
                    seq: 1,
                    bytes: 21,
                    server_time_ms: 0,
                    late: false,
                },
            });
        }
        let summary = Summary::new(samples, start, &args);
        assert!(!summary.succeeded(&args, &Traffic::default()));
        assert_eq!(summary.snapshots, 3);
        assert_eq!(summary.measured_snapshots, 2);
        assert_eq!(summary.tick_gaps, 1);
        assert_eq!(
            summary.interval,
            [Duration::from_millis(200), Duration::from_millis(250)]
        );
        assert_eq!(summary.ack_delay.len(), 2);
        assert_eq!(summary.rtt.len(), 2);
        assert_eq!(summary.stalls, 1);
        assert_eq!(
            summary.longest,
            Some(ReceiveGap {
                interval: Duration::from_millis(250),
                t: Duration::from_millis(3250),
                bot: 1,
                kind: GapKind::BetweenSnapshots,
            })
        );
    }

    #[test]
    fn gap_at_end_counts_as_stall_but_stays_out_of_distribution() {
        let args = Args::parse_from(["edge-bot"]);
        let mut samples = Samples::default();
        samples.timings.push(Timing::Snapshot {
            t: Duration::from_millis(1200),
            bot: 0,
            gap: Some(1),
            interval: Some(Duration::from_millis(33)),
            ack_delay: None,
            server_time_ms: 1200,
        });
        for (bot, t_ms, interval_ms) in [(0, 1300, 500), (1, 900, 900), (2, 2000, 200)] {
            samples.add(Record {
                t: Duration::from_millis(t_ms),
                bot,
                player_id: None,
                kind: Kind::GapAtEnd {
                    tick: Some(2),
                    interval: Duration::from_millis(interval_ms),
                },
            });
        }

        let summary = Summary::new(samples, Duration::ZERO, &args);
        assert_eq!(summary.stalls, 1);
        assert_eq!(summary.stalls_at_end, 1);
        assert_eq!(summary.slow, SlowIntervals::default());
        assert_eq!(summary.interval, [Duration::from_millis(33)]);
        assert_eq!(summary.snapshots, 1);
        assert_eq!(
            summary.longest,
            Some(ReceiveGap {
                interval: Duration::from_millis(500),
                t: Duration::from_millis(1300),
                bot: 0,
                kind: GapKind::AtEnd,
            })
        );
    }

    #[test]
    fn gap_at_start_counts_only_at_or_after_warmup_and_stays_out_of_distribution() {
        let args = Args::parse_from(["edge-bot"]);
        let start = Duration::from_secs(2);
        for (t_ms, interval_ms, counted) in [
            (2500, 500, false),
            (3000, 1000, true),
            (3100, 1100, true),
            (3100, 500, true),
        ] {
            let mut samples = Samples::default();
            samples.timings.push(Timing::Snapshot {
                t: Duration::from_millis(3200),
                bot: 0,
                gap: Some(1),
                interval: Some(Duration::from_millis(33)),
                ack_delay: None,
                server_time_ms: 3200,
            });
            let t = Duration::from_millis(t_ms);
            let interval = Duration::from_millis(interval_ms);
            samples.add(Record {
                t,
                bot: 0,
                player_id: None,
                kind: Kind::GapAtStart { tick: 1, interval },
            });

            let summary = Summary::new(samples, start, &args);
            assert_eq!(summary.stalls, u64::from(counted));
            assert_eq!(summary.stalls_at_end, 0);
            assert_eq!(summary.snapshots, 1);
            assert_eq!(summary.interval, [Duration::from_millis(33)]);
            let longest = summary.longest.unwrap();
            if counted {
                assert_eq!(
                    longest,
                    ReceiveGap {
                        interval,
                        t,
                        bot: 0,
                        kind: GapKind::AtStart
                    }
                );
            } else {
                assert_eq!(longest.kind, GapKind::BetweenSnapshots);
                assert_eq!(longest.interval, Duration::from_millis(33));
            }
        }
    }
}
