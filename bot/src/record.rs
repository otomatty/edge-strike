use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::Path,
    time::Duration,
};

use edge_shared::protocol::PlayerId;
use tokio::sync::{mpsc, oneshot};

use crate::stats::Samples;

const HEADER: &str = "t_ms,bot,player_id,kind,server_tick,tick_gap,interval_ms,rtt_ms,ack_delay_ms,bytes,players,hits,seq,server_time_ms,detail";

pub(crate) struct Record {
    pub t: Duration,
    pub bot: u32,
    pub player_id: Option<PlayerId>,
    pub kind: Kind,
}

pub(crate) struct RecordBatch {
    pub record: Record,
    pub preceding: Option<Box<Record>>,
}

impl RecordBatch {
    pub(crate) fn into_records(self) -> impl Iterator<Item = Record> {
        self.preceding
            .into_iter()
            .map(|record| *record)
            .chain([self.record])
    }
}

pub(crate) enum Kind {
    Connected {
        tick_hz: u8,
        rtt: Duration,
    },
    Snapshot {
        tick: u32,
        gap: Option<u32>,
        interval: Option<Duration>,
        ack_delay: Option<Duration>,
        bytes: usize,
        players: usize,
        hits: u16,
        seq: u32,
        server_time_ms: u64,
    },
    GapAtStart {
        tick: u32,
        interval: Duration,
    },
    GapAtEnd {
        tick: Option<u32>,
        interval: Duration,
    },
    Pong {
        rtt: Option<Duration>,
        seq: u32,
        bytes: usize,
        server_time_ms: u64,
        late: bool,
    },
    PingTimeout {
        seq: u32,
        timeout_ms: u64,
    },
    Closed(String),
    Error(String),
}

impl Record {
    fn write(&self, out: &mut impl Write) -> io::Result<()> {
        let mut fields: [String; 15] = Default::default();
        fields[0] = ms(self.t);
        fields[1] = self.bot.to_string();
        fields[2] = display(self.player_id.map(|id| id.0));
        fields[3] = match &self.kind {
            Kind::Connected { tick_hz, rtt } => {
                fields[7] = ms(*rtt);
                fields[14] = format!("tick_hz={tick_hz}");
                "connected"
            }
            Kind::Snapshot {
                tick,
                gap,
                interval,
                ack_delay,
                bytes,
                players,
                hits,
                seq,
                server_time_ms,
            } => {
                fields[4] = tick.to_string();
                fields[5] = display(*gap);
                fields[6] = interval.map(ms).unwrap_or_default();
                fields[8] = ack_delay.map(ms).unwrap_or_default();
                fields[9] = bytes.to_string();
                fields[10] = players.to_string();
                fields[11] = hits.to_string();
                fields[12] = seq.to_string();
                fields[13] = server_time_ms.to_string();
                "snapshot"
            }
            Kind::GapAtStart { tick, interval } => {
                fields[4] = tick.to_string();
                fields[6] = ms(*interval);
                "gap_at_start"
            }
            Kind::GapAtEnd { tick, interval } => {
                fields[4] = display(*tick);
                fields[6] = ms(*interval);
                "gap_at_end"
            }
            Kind::Pong {
                rtt,
                seq,
                bytes,
                server_time_ms,
                late,
            } => {
                fields[7] = rtt.map(ms).unwrap_or_default();
                fields[9] = bytes.to_string();
                fields[12] = seq.to_string();
                fields[13] = server_time_ms.to_string();
                if *late {
                    fields[14] = "late".into();
                }
                "pong"
            }
            Kind::PingTimeout { seq, timeout_ms } => {
                fields[12] = seq.to_string();
                fields[14] = format!("timeout_ms={timeout_ms}");
                "ping_timeout"
            }
            Kind::Closed(detail) => {
                fields[14] = csv_detail(detail);
                "closed"
            }
            Kind::Error(detail) => {
                fields[14] = csv_detail(detail);
                "error"
            }
        }
        .to_owned();
        writeln!(out, "{}", fields.join(","))
    }
}

fn ms(duration: Duration) -> String {
    format!("{:.3}", duration.as_secs_f64() * 1000.0)
}

fn display(value: Option<impl ToString>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

fn csv_detail(value: &str) -> String {
    let value = value.replace([',', '\r', '\n'], " ");
    if value.contains('"') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

pub(crate) fn write_csv(
    path: &Path,
    mut records: mpsc::UnboundedReceiver<RecordBatch>,
    ready: oneshot::Sender<()>,
) -> io::Result<Samples> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    let mut out = BufWriter::new(File::create(path)?);
    writeln!(out, "{HEADER}")?;
    let _ = ready.send(());
    let mut samples = Samples::default();
    while let Some(batch) = records.blocking_recv() {
        for record in batch.into_records() {
            record.write(&mut out)?;
            samples.add(record);
        }
    }
    out.flush()?;
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_rows_match_header_and_escape_details() {
        let mut out = Vec::new();
        let mut record = Record {
            t: Duration::from_micros(1234),
            bot: 2,
            player_id: None,
            kind: Kind::Error("切断,理由\r\n行".into()),
        };
        record.write(&mut out).unwrap();
        record.player_id = Some(PlayerId(4));
        record.kind = Kind::Snapshot {
            tick: 11,
            gap: None,
            interval: None,
            ack_delay: None,
            bytes: 28,
            players: 0,
            hits: 0,
            seq: 0,
            server_time_ms: 123,
        };
        record.write(&mut out).unwrap();

        let output = String::from_utf8(out).unwrap();
        let lines: Vec<_> = output.lines().collect();
        for line in &lines {
            assert_eq!(line.split(',').count(), HEADER.split(',').count());
        }
        assert_eq!(lines[0], "1.234,2,,error,,,,,,,,,,,切断 理由  行");
        assert_eq!(lines[1], "1.234,2,4,snapshot,11,,,,,28,0,0,0,123,");
        assert_eq!(csv_detail("引用 \"値\""), "\"引用 \"\"値\"\"\"");
    }

    #[test]
    fn gap_at_start_row_matches_header_and_includes_player() {
        let mut out = Vec::new();
        let record = |kind| Record {
            t: Duration::from_secs(2),
            bot: 2,
            player_id: Some(PlayerId(4)),
            kind,
        };
        let batch = RecordBatch {
            record: record(Kind::Snapshot {
                tick: 11,
                gap: None,
                interval: None,
                ack_delay: None,
                bytes: 28,
                players: 0,
                hits: 0,
                seq: 0,
                server_time_ms: 0,
            }),
            preceding: Some(Box::new(record(Kind::GapAtStart {
                tick: 11,
                interval: Duration::from_millis(500),
            }))),
        };
        for record in batch.into_records() {
            record.write(&mut out).unwrap();
        }
        let output = String::from_utf8(out).unwrap();
        let lines: Vec<_> = output.lines().collect();
        for line in &lines {
            assert_eq!(line.split(',').count(), HEADER.split(',').count());
        }
        assert_eq!(
            lines,
            [
                "2000.000,2,4,gap_at_start,11,,500.000,,,,,,,,",
                "2000.000,2,4,snapshot,11,,,,,28,0,0,0,0,",
            ]
        );
    }

    #[test]
    fn gap_at_end_row_matches_header_and_has_optional_tick() {
        for (tick, expected) in [(Some(11), "11"), (None, "")] {
            let mut out = Vec::new();
            Record {
                t: Duration::from_secs(2),
                bot: 2,
                player_id: Some(PlayerId(4)),
                kind: Kind::GapAtEnd {
                    tick,
                    interval: Duration::from_millis(500),
                },
            }
            .write(&mut out)
            .unwrap();
            let row = String::from_utf8(out).unwrap();
            assert_eq!(row.trim_end().split(',').count(), HEADER.split(',').count());
            assert_eq!(
                row,
                format!("2000.000,2,4,gap_at_end,{expected},,500.000,,,,,,,,\n")
            );
        }
    }

    #[test]
    fn ping_timeout_and_pong_rows_match_header() {
        let mut out = Vec::new();
        let mut record = Record {
            t: Duration::from_secs(2),
            bot: 2,
            player_id: Some(PlayerId(4)),
            kind: Kind::PingTimeout {
                seq: 7,
                timeout_ms: 1000,
            },
        };
        record.write(&mut out).unwrap();
        for late in [true, false] {
            record.kind = Kind::Pong {
                rtt: Some(Duration::from_millis(1200)),
                seq: 7,
                bytes: 21,
                server_time_ms: 123,
                late,
            };
            record.write(&mut out).unwrap();
        }
        let output = String::from_utf8(out).unwrap();
        let lines: Vec<_> = output.lines().collect();
        for line in &lines {
            assert_eq!(line.split(',').count(), 15, "CSV の列数が変わっています");
        }
        assert_eq!(
            lines,
            [
                "2000.000,2,4,ping_timeout,,,,,,,,,7,,timeout_ms=1000",
                "2000.000,2,4,pong,,,,1200.000,,21,,,7,123,late",
                "2000.000,2,4,pong,,,,1200.000,,21,,,7,123,",
            ]
        );
    }
}
