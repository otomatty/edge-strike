//! 1部屋を1試合使ったときの概算。単価は docs/measurement.md §8 と docs/realtime-cost.md。

use crate::session::Traffic;
use edge_shared::protocol::{HELLO_LEN, WELCOME_LEN};
use std::time::Duration;

const MESSAGES_PER_REQUEST: u128 = 20;
const MB_PER_OBJECT: u128 = 128;
const MB_NS_PER_GB_SECOND: u128 = 1_000 * 1_000_000_000;
const MILLION: u128 = 1_000_000;
const PLAN_CENTS: u128 = 500;
const BYTES_PER_GB: u128 = 1_000_000_000;
const INCLUDED_BYTES: u128 = 1_000 * BYTES_PER_GB;
const USD_PER_GB: f64 = 0.05;

/// SFU の購読側に出るゲームデータをボットの観測値から概算する。
#[derive(Debug, PartialEq)]
pub(crate) struct Sfu {
    to_relay: u128,
    to_players: u128,
}

impl Sfu {
    pub(crate) fn new(connections: usize, traffic: &Traffic) -> Option<Self> {
        // 1接続1回の Hello / Welcome は WebSocket に流れ、SFU を通らない。
        let count = connections as u128;
        if count == 0 || u128::from(traffic.hello) != count {
            return None;
        }
        Some(Self {
            to_relay: u128::from(traffic.sent_bytes).checked_sub(count * HELLO_LEN as u128)?,
            to_players: u128::from(traffic.received_bytes)
                .checked_sub(count * WELCOME_LEN as u128)?
                + u128::from(traffic.discarded_state_bytes),
        })
    }

    fn monthly_bytes(&self, matches: u16) -> u128 {
        (self.to_relay + self.to_players) * u128::from(matches)
    }

    fn chargeable_bytes(&self, matches: u16) -> u128 {
        self.monthly_bytes(matches).saturating_sub(INCLUDED_BYTES)
    }

    pub(crate) fn print_estimate(&self) {
        println!(
            "Realtime SFU 1試合の送出量の目安 参加者向け {} B、中継向け {} B（ゲームデータのみ）",
            self.to_players, self.to_relay,
        );
        println!(
            "SFU と TURN の共有枠が月 1,000 GB 残っていると仮定。通信のヘッダー、損失、中継の運用費を除く。詳細は docs/realtime-cost.md"
        );
        for matches in [1_000, 10_000] {
            let gb = self.monthly_bytes(matches) as f64 / BYTES_PER_GB as f64;
            let over = self.chargeable_bytes(matches) as f64 / BYTES_PER_GB as f64;
            println!(
                "月 {matches} 試合 SFU {gb:.3} GB、共有枠適用後 ${:.2}、共有枠を使い切っている場合 ${:.2}",
                over * USD_PER_GB,
                gb * USD_PER_GB,
            );
        }
    }
}

pub(crate) struct Usage {
    // 1/20 リクエスト単位のまま月単位に集計し、端数の切り上げは最後に行う。
    request_units: u128,
    room_time: Duration,
}

#[derive(Debug, PartialEq)]
struct Overage {
    requests_cents: u128,
    duration_cents: u128,
}

impl Usage {
    pub(crate) fn new(connections: usize, traffic: &Traffic) -> Self {
        // アプリの Ping もバイナリメッセージ。WebSocket 制御フレームとは別。
        let messages =
            u128::from(traffic.hello) + u128::from(traffic.inputs) + u128::from(traffic.pings);
        Self {
            request_units: connections as u128 * MESSAGES_PER_REQUEST + messages,
            room_time: traffic.room_time,
        }
    }

    pub(crate) fn requests(&self) -> f64 {
        self.request_units as f64 / MESSAGES_PER_REQUEST as f64
    }

    fn monthly_overage(&self, matches: u16) -> Overage {
        let requests = self.request_units * u128::from(matches);
        let mb_ns = self.room_time.as_nanos() * MB_PER_OBJECT * u128::from(matches);
        // リクエストと稼働時間にはそれぞれ月間の込み枠と課金単位がある。
        Overage {
            requests_cents: requests
                .saturating_sub(MILLION * MESSAGES_PER_REQUEST)
                .div_ceil(MILLION * MESSAGES_PER_REQUEST)
                * 15,
            duration_cents: mb_ns
                .saturating_sub(400_000 * MB_NS_PER_GB_SECOND)
                .div_ceil(MILLION * MB_NS_PER_GB_SECOND)
                * 1_250,
        }
    }

    pub(crate) fn print_estimate(&self) {
        let seconds = self.room_time.as_secs_f64();
        let gb_seconds = seconds * MB_PER_OBJECT as f64 / 1_000.0;
        println!(
            "1試合の観測時間 {seconds:.3} 秒 (最初の Welcome から計測終了まで)、DO 推定 {gb_seconds:.3} GB-s"
        );
        println!(
            "Workers Paid の概算 (USD、他の利用なし、基本料月5ドル、出典は docs/measurement.md)"
        );
        for matches in [1_000, 10_000] {
            let Overage {
                requests_cents,
                duration_cents,
            } = self.monthly_overage(matches);
            let overage = requests_cents + duration_cents;
            println!(
                "月 {matches} 試合 リクエスト超過 ${:.2}、稼働時間超過 ${:.2}、超過計 ${:.2}、基本料込み ${:.2}",
                requests_cents as f64 / 100.0,
                duration_cents as f64 / 100.0,
                overage as f64 / 100.0,
                (PLAN_CENTS + overage) as f64 / 100.0,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sfu_counts_each_direction_once_and_excludes_websocket_control() {
        let mut traffic = Traffic {
            hello: 2,
            sent_bytes: 2 * HELLO_LEN as u64 + 43,
            received_bytes: 2 * WELCOME_LEN as u64 + 160,
            ..Traffic::default()
        };
        let estimate = Sfu::new(2, &traffic).unwrap();
        assert_eq!(estimate.to_players, 160);
        assert_eq!(estimate.to_relay, 43);
        assert_eq!(estimate.monthly_bytes(1_000), 203_000);
        traffic += Traffic {
            discarded_state_bytes: 80,
            ..Traffic::default()
        };
        let repeated = Sfu::new(2, &traffic).unwrap();
        assert_eq!(repeated.to_players, 240);
        assert_eq!(repeated.to_relay, 43);
        assert_eq!(traffic.received_bytes, 2 * WELCOME_LEN as u64 + 160);
        assert_eq!(Sfu::new(1, &traffic), None);
        traffic.received_bytes = 0;
        assert_eq!(Sfu::new(2, &traffic), None);
    }

    #[test]
    fn sfu_deducts_the_shared_allowance_once_after_combining_the_two_directions() {
        let mut estimate = Sfu {
            to_relay: 10_000_000,
            to_players: 90_000_000,
        };
        assert_eq!(estimate.chargeable_bytes(1_000), 0);
        assert_eq!(estimate.chargeable_bytes(10_000), 0);
        estimate.to_relay += 1;
        assert_eq!(estimate.chargeable_bytes(10_000), 10_000);
    }

    #[test]
    fn one_room_uses_the_longest_session_and_all_inbound_messages() {
        let mut room = Traffic::default();
        for bot in 0..8 {
            room += Traffic {
                room_time: Duration::from_millis(600_000 - 50 * bot),
                hello: 1,
                inputs: 36_000,
                pings: 1_200,
                received: 18_000,
                ..Traffic::default()
            };
        }
        let usage = Usage::new(8, &room);
        assert_eq!(usage.room_time, Duration::from_secs(600));
        assert_eq!(usage.requests(), 14_888.4);
        assert_eq!(
            usage.monthly_overage(1_000),
            Overage {
                requests_cents: 210,
                duration_cents: 0,
            }
        );
        assert_eq!(
            usage.monthly_overage(10_000),
            Overage {
                requests_cents: 2_220,
                duration_cents: 1_250,
            }
        );
    }

    #[test]
    fn exact_allowances_are_free_and_one_more_message_or_nanosecond_rounds_up() {
        let mut traffic = Traffic {
            inputs: 19_980,
            room_time: Duration::from_secs(3_125),
            ..Traffic::default()
        };
        assert_eq!(
            Usage::new(1, &traffic).monthly_overage(1_000),
            Overage {
                requests_cents: 0,
                duration_cents: 0,
            }
        );
        traffic.inputs += 1;
        traffic.room_time += Duration::from_nanos(1);
        assert_eq!(
            Usage::new(1, &traffic).monthly_overage(1_000),
            Overage {
                requests_cents: 15,
                duration_cents: 1_250,
            }
        );
    }

    #[test]
    fn cloudflare_websocket_example_rounds_each_dimension_independently() {
        // 公式の計算例2。1か月分をまとめて1回として渡す。
        let traffic = Traffic {
            inputs: 72_000_000,
            room_time: Duration::from_secs(86_400_000),
            ..Traffic::default()
        };
        assert_eq!(
            Usage::new(150_000, &traffic).monthly_overage(1),
            Overage {
                requests_cents: 45,
                duration_cents: 13_750,
            }
        );
    }
}
