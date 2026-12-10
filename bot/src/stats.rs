use std::time::Duration;

use crate::{
    Args,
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
                ..
            } => self.timings.push(Timing::Snapshot {
                t: record.t,
                bot: record.bot,
                gap,
                interval,
                ack_delay,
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
    longest: Option<ReceiveGap>,
    stalls: u64,
    stalls_at_end: u64,
    snapshots: u64,
    measured_snapshots: u64,
    tick_gaps: u64,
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
            longest: None,
            stalls: 0,
            stalls_at_end: 0,
            snapshots: 0,
            measured_snapshots: 0,
            tick_gaps: 0,
        };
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
                } => {
                    summary.snapshots += 1;
                    if t < cutoff {
                        continue;
                    }
                    summary.measured_snapshots += 1;
                    summary.tick_gaps += u64::from(gap.is_some_and(|value| value != 1));
                    summary.ack_delay.extend(ack_delay);
                    if let Some(interval) = interval {
                        summary.interval.push(interval);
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

    pub(crate) fn succeeded(&self) -> bool {
        !self.connected.is_empty() && self.snapshots != 0
    }

    pub(crate) fn print(mut self, args: &Args, traffic: &Traffic) {
        println!("ウォームアップ後の集計 (ミリ秒)");
        println!("指標 | 件数 | 平均 | 中央値 | p95 | p99 | 最大");
        print_metric("受信間隔", &mut self.interval);
        print_metric("往復遅延", &mut self.rtt);
        print_metric("入力の反映までの時間", &mut self.ack_delay);
        if let Some(ReceiveGap {
            interval,
            t,
            bot,
            kind,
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
        println!("ティック番号の差が 1 以外だった回数 {}", self.tick_gaps);
        print_snapshots(
            "計測全体",
            self.snapshots,
            args.tick_hz,
            args.duration_secs,
            connected,
        );

        let sent = traffic.hello + traffic.inputs + traffic.pings;
        println!(
            "送信 入力 {} 件、ping {} 件、Hello {} 件、計 {} バイト",
            traffic.inputs, traffic.pings, traffic.hello, traffic.sent_bytes
        );
        println!(
            "受信 {} 件、{} バイト",
            traffic.received, traffic.received_bytes
        );
        let requests = sent as f64 / 20.0 + connected as f64;
        println!(
            "DO リクエスト数の見積もり {requests:.2} 件 (受信 20 件を 1 リクエストと数える。出典は docs/measurement.md)"
        );

        self.connected.sort_unstable();
        for (bot, tick_hz) in self.connected {
            if u32::from(tick_hz) != args.tick_hz {
                println!(
                    "警告 ボット {bot} のティックレートは {tick_hz} Hz (要求 {} Hz)",
                    args.tick_hz
                );
            }
        }
        println!(
            "接続成功 {connected} 体、接続失敗 {} 体、途中切断 {} 体",
            args.players as usize - connected,
            traffic.interrupted
        );
        println!("CSV {}", args.out.display());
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
                },
            });
        }
        let summary = Summary::new(samples, start, &args);
        assert!(summary.succeeded());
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
