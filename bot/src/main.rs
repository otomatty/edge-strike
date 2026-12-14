mod cost;
mod record;
mod session;
mod stats;
mod transport;

use transport::Transport;

use std::{
    error::Error,
    path::PathBuf,
    process::ExitCode,
    sync::Arc,
    time::{Duration, Instant},
};

use clap::{Parser, ValueEnum, value_parser};
use edge_shared::constants::{DEFAULT_TICK_HZ, MAX_PLAYERS, TICK_RATES_HZ};
use tokio::{
    sync::{mpsc, watch},
    task::{self, JoinSet},
};

#[derive(Clone, Copy, ValueEnum)]
enum Timer {
    Interval,
    Timeout,
}

#[derive(Parser)]
#[command(about = "edge-strike の計測ボット")]
struct Args {
    /// WebSocket 直結か、edge-relay 経由の DataChannel を使う
    #[arg(long, value_enum, default_value = "websocket")]
    transport: Transport,
    /// 接続先のルート。realtime は中継の URL を指定する
    #[arg(
        long,
        default_value = "ws://127.0.0.1:8787",
        default_value_if("transport", "realtime", "ws://127.0.0.1:8790")
    )]
    url: String,
    #[arg(long, default_value_t = 2, value_parser = value_parser!(u32).range(1..=MAX_PLAYERS as i64))]
    players: u32,
    #[arg(long, default_value_t = DEFAULT_TICK_HZ, value_parser = parse_tick_hz)]
    tick_hz: u32,
    #[arg(long, default_value_t = 60, value_parser = value_parser!(u32).range(1..=240))]
    input_hz: u32,
    #[arg(long, default_value_t = 30)]
    duration_secs: u64,
    /// 成功した計測を1試合として DO と、案 B では Realtime SFU の月額も試算する
    #[arg(long)]
    estimate_cost: bool,
    #[arg(long, default_value = "out/bot.csv")]
    out: PathBuf,
    #[arg(long, default_value = "bench")]
    room: String,
    #[arg(long, value_enum, default_value = "interval")]
    timer: Timer,
    #[arg(long, default_value_t = 0, value_parser = value_parser!(u32).range(0..=4096))]
    rays: u32,
    #[arg(long, default_value_t = 0, value_parser = value_parser!(u32).range(0..=64))]
    rewind: u32,
    #[arg(long)]
    hint: Option<String>,
    #[arg(long, default_value_t = 2, value_parser = value_parser!(u32).range(0..=20))]
    ping_hz: u32,
    #[arg(long, default_value_t = 1000, value_parser = value_parser!(u64).range(1..=60000))]
    ping_timeout_ms: u64,
    #[arg(long, default_value_t = 10)]
    fire_every: u32,
    #[arg(long, default_value_t = 200)]
    stall_ms: u64,
    #[arg(long, default_value_t = 1)]
    warmup_secs: u64,
    #[arg(long, default_value_t = 1)]
    seed: u64,
}

fn parse_tick_hz(value: &str) -> Result<u32, String> {
    let tick_hz = value
        .parse()
        .map_err(|_| format!("ティックレートは整数で指定してください ({value})"))?;

    if TICK_RATES_HZ.contains(&tick_hz) {
        Ok(tick_hz)
    } else {
        Err(format!(
            "対応するティックレートは {TICK_RATES_HZ:?} Hz です"
        ))
    }
}

fn main() -> ExitCode {
    let epoch = Instant::now();
    let args = Args::parse();
    let result = tokio::runtime::Runtime::new()
        .map_err(Box::<dyn Error>::from)
        .and_then(|runtime| runtime.block_on(run(args, epoch)));
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("計測に失敗しました ({error})");
            ExitCode::FAILURE
        }
    }
}

async fn run(args: Args, epoch: Instant) -> Result<bool, Box<dyn Error>> {
    #[allow(deprecated, reason = "指定された ring の暗号プロバイダーを使うため")]
    let tls = rustls::crypto::ring::default_provider();
    tls.install_default()
        .map_err(|_| "TLS の暗号プロバイダーを設定できませんでした")?;

    let duration = Duration::from_secs(args.duration_secs);
    epoch.checked_add(duration).ok_or("計測時間が長すぎます")?;

    let (records_tx, records_rx) = mpsc::unbounded_channel();
    let (csv_ready_tx, csv_ready_rx) = tokio::sync::oneshot::channel();
    let path = args.out.clone();
    let writer = task::spawn_blocking(move || record::write_csv(&path, records_rx, csv_ready_tx));
    if csv_ready_rx.await.is_err() {
        writer.await??;
        return Err("CSV を開けませんでした".into());
    }

    let args = Arc::new(args);
    let url: Arc<str> = session::connection_url(&args).into();
    let (ready_tx, mut ready_rx) = mpsc::channel(1);
    let (start_tx, start_rx) = watch::channel(None);
    let mut bots = JoinSet::new();
    for bot in 0..args.players {
        bots.spawn(session::run(
            bot,
            epoch,
            Arc::clone(&args),
            Arc::clone(&url),
            records_tx.clone(),
            ready_tx.clone(),
            start_rx.clone(),
        ));
    }
    drop(records_tx);
    drop(ready_tx);

    // 準備に失敗したボットも送信側を手放すため、残りのボットは計測を開始できる。
    ready_rx.recv().await;
    // 開始時刻の取得から通知までに受信側が古い値を再度読むことを防ぐ。
    start_tx.send_modify(|slot| {
        let start = Instant::now();
        *slot = start
            .checked_add(duration)
            .map(|deadline| session::Window { start, deadline });
    });
    let start = start_tx.borrow().ok_or("計測時間が長すぎます")?.start;

    let mut traffic = session::Traffic::default();
    while let Some(result) = bots.join_next().await {
        traffic += result?;
    }
    let samples = writer.await??;
    let summary = stats::Summary::new(samples, start.duration_since(epoch), &args);
    let succeeded = summary.succeeded(&args, &traffic);
    summary.print(&args, &traffic);
    Ok(succeeded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_transport_uses_its_own_port_unless_overridden() {
        let default = Args::parse_from(["edge-bot"]);
        assert_eq!(default.transport, Transport::Websocket);
        assert_eq!(default.url, "ws://127.0.0.1:8787");
        let realtime = Args::parse_from(["edge-bot", "--transport", "realtime"]);
        assert_eq!(realtime.transport, Transport::Realtime);
        assert_eq!(realtime.url, "ws://127.0.0.1:8790");
        let custom = Args::parse_from([
            "edge-bot",
            "--transport",
            "realtime",
            "--url",
            "wss://example.com",
        ]);
        assert_eq!(custom.url, "wss://example.com");
        assert!(Args::try_parse_from(["edge-bot", "--transport", "auto"]).is_err());
    }

    #[test]
    fn tick_rate_argument_accepts_only_supported_rates() {
        let defaults = Args::try_parse_from(["edge-bot"]).expect("既定値を読み込める");
        assert_eq!(defaults.tick_hz, DEFAULT_TICK_HZ);

        for rate in TICK_RATES_HZ {
            let args = Args::try_parse_from(["edge-bot", "--tick-hz", &rate.to_string()])
                .expect("対応するティックレートを指定できる");
            assert_eq!(args.tick_hz, rate);
        }

        for value in ["45", "invalid"] {
            assert!(Args::try_parse_from(["edge-bot", "--tick-hz", value]).is_err());
        }
    }

    #[test]
    fn arguments_enforce_ranges_and_timer_values() {
        for (option, values) in [
            ("--players", ["0", "17"]),
            ("--input-hz", ["0", "241"]),
            ("--rays", ["-1", "4097"]),
            ("--rewind", ["-1", "65"]),
            ("--ping-hz", ["-1", "21"]),
            ("--ping-timeout-ms", ["0", "60001"]),
            ("--timer", ["invalid", "Interval"]),
        ] {
            for value in values {
                assert!(Args::try_parse_from(["edge-bot", option, value]).is_err());
            }
        }
        assert!(
            Args::try_parse_from([
                "edge-bot",
                "--players",
                "16",
                "--ping-hz",
                "0",
                "--timer",
                "timeout"
            ])
            .is_ok()
        );
    }

    #[test]
    fn ping_timeout_argument_defaults_and_accepts_bounds() {
        let defaults = Args::parse_from(["edge-bot"]);
        assert_eq!(defaults.ping_timeout_ms, 1000);
        for ms in [1, 60000] {
            let args = Args::try_parse_from(["edge-bot", "--ping-timeout-ms", &ms.to_string()])
                .expect("期限の範囲の端を指定できる");
            assert_eq!(args.ping_timeout_ms, ms);
        }
    }
}
