use std::path::PathBuf;

use clap::Parser;
use edge_shared::constants::{DEFAULT_TICK_HZ, TICK_RATES_HZ};

#[derive(Parser)]
#[command(about = "edge-strike の計測ボット")]
struct Args {
    #[arg(long, default_value = "ws://127.0.0.1:8787")]
    url: String,
    #[arg(long, default_value_t = 2)]
    players: u32,
    #[arg(long, default_value_t = DEFAULT_TICK_HZ, value_parser = parse_tick_hz)]
    tick_hz: u32,
    #[arg(long, default_value_t = 60)]
    input_hz: u32,
    #[arg(long, default_value_t = 30)]
    duration_secs: u64,
    #[arg(long, default_value = "out/bot.csv")]
    out: PathBuf,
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

fn main() {
    let args = Args::parse();
    println!("url={}", args.url);
    println!("players={}", args.players);
    println!("tick-hz={}", args.tick_hz);
    println!("input-hz={}", args.input_hz);
    println!("duration-secs={}", args.duration_secs);
    println!("out={}", args.out.display());
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
