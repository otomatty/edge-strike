//! ローカル計測専用の WASM 実行例。Worker の配布物には含めない。

use std::{f32::consts::TAU, hint::black_box, mem::size_of};

use edge_shared::{
    movement::MoveInput,
    protocol::{InputFrame, patch_snapshot_ack},
};

#[path = "../src/room.rs"]
#[allow(dead_code, reason = "通信と休止・復元に使う処理は計測の対象外")]
mod room;

use room::{Room, Settings};

const PLAYERS: usize = 8;
const TICK_HZ: u32 = 30;

// この実行例だけで使う固有のエクスポート名。外部との受け渡しは整数に限る。
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn edge_profile_room_bytes() -> usize {
    size_of::<Room>()
}

// この実行例だけで使う固有のエクスポート名。ポインターを受け取らない。
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn edge_profile_ticks(rays: u32, rewind: u32, ticks: u32) -> u32 {
    let settings = Settings {
        tick_hz: TICK_HZ,
        rays: u16::try_from(rays).expect("負荷条件の範囲外"),
        rewind: rewind as usize,
        ..Settings::default()
    };
    assert!(settings.valid() && (1..=60 * TICK_HZ).contains(&ticks));
    let mut room = Room::default();
    let players = std::array::from_fn::<_, PLAYERS, _>(|_| room.join(settings).unwrap());
    let mut checksum = 0;
    for tick in 1..=ticks {
        // 入力 60 Hz、配信 30 Hz。同じ経路を繰り返し、比較する 2 条件の位置をそろえる。
        for seq in [tick * 2 - 1, tick * 2] {
            for (index, player) in players.iter().enumerate() {
                let phase = index as f32 / PLAYERS as f32 + (seq % 360) as f32 / 360.0;
                room.receive_input(
                    *player,
                    InputFrame {
                        seq,
                        client_time_us: u64::from(seq) * 1_000_000 / u64::from(TICK_HZ * 2),
                        input: MoveInput {
                            forward: 1.0,
                            yaw: phase * TAU,
                            ..MoveInput::default()
                        },
                        fire: seq.is_multiple_of(10),
                    },
                );
            }
        }

        let output = room.step(u64::from(tick) * 1000 / u64::from(TICK_HZ));
        for (seq, time) in output.acks.into_iter().flatten() {
            patch_snapshot_ack(output.bytes, seq, time).unwrap();
            black_box(&*output.bytes);
        }
        if tick == ticks {
            // 末尾の配信内容を照合し、反復で入力や計算結果が変わった場合に気付けるようにする。
            checksum = output.bytes.iter().fold(0_u32, |sum, &byte| {
                sum.wrapping_mul(31).wrapping_add(u32::from(byte))
            });
        }
    }
    checksum
}

fn main() {
    // ネイティブで実行した場合も、計測条件ごとの再現性だけは確認できる。
    for rewind in [0, 6] {
        let result = edge_profile_ticks(200, rewind, 60);
        assert_eq!(result, edge_profile_ticks(200, rewind, 60));
    }
}
