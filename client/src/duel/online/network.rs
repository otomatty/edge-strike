//! アプリの描画と切り離した1試合分の通信。どちら向きも最新1件だけを保持する。
use std::{sync::Arc, time::Duration};

use anyhow::{Result, bail};
use edge_realtime::{Link, Mode};
use edge_shared::protocol::{
    ClientMessage, PONG_LEN, ServerMessage,
    duel::{Command, Phase, SQUAD_VERSION, State, VERSION},
};
use tokio::{
    runtime::Builder,
    sync::watch,
    time::{Instant, sleep_until, timeout},
};

use super::{LinkStats, Room, health::Probe};
use edge_shared::duel::Arena;

const KEEP_ALIVE: Duration = Duration::from_secs(1);
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Default)]
pub(super) enum Update {
    #[default]
    Connecting,
    Frame(usize, Arc<State>, LinkStats),
    Disconnected,
}

pub(super) struct Network {
    commands: watch::Sender<Command>,
    updates: watch::Receiver<Update>,
}

impl Network {
    pub fn connect(room: &Room, arena: Arena) -> Self {
        let (commands, input) = watch::channel(Command::default());
        let (output, updates) = watch::channel(Update::Connecting);
        let url = room.url(arena);
        let teams = room.teams();
        let worker = std::thread::Builder::new()
            .name("edge-duel".to_string())
            .spawn(move || {
                let result = Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(anyhow::Error::from)
                    .and_then(|runtime| runtime.block_on(run(&url, arena, teams, input, &output)));
                if let Err(error) = result {
                    bevy::log::warn!("通信対戦の接続を終了しました ({error})");
                    output.send_replace(Update::Disconnected);
                }
            });
        if let Err(error) = worker {
            bevy::log::warn!("通信スレッドを開始できませんでした ({error})");
        }
        Self { commands, updates }
    }

    pub fn latest(&mut self) -> Update {
        let closed = self.updates.has_changed().is_err();
        let update = self.updates.borrow_and_update().clone();
        // 正常終了の場合はスレッドが先に抜けても最後の得点を使う。
        if closed && !matches!(&update, Update::Frame(_, state, _) if terminal(state)) {
            return Update::Disconnected;
        }
        update
    }

    pub fn send(&self, command: Command) {
        self.commands.send_replace(command);
    }
}

fn terminal(state: &State) -> bool {
    state.phase == Phase::Abandoned || state.game.outcome().is_some()
}

async fn run(
    url: &str,
    arena: Arena,
    teams: bool,
    input: watch::Receiver<Command>,
    output: &watch::Sender<Update>,
) -> Result<()> {
    // 画面を離れたら、交渉や最初の状態の到着を待たずに終了する。
    let mut link = tokio::select! {
        _ = output.closed() => return Ok(()),
        result = Link::connect_for(url, if teams { Mode::Squad } else { Mode::Duel }) => result?,
    };
    let result = tokio::select! {
        _ = output.closed() => Ok(()),
        result = exchange(&mut link, arena, teams, input, output) => result,
    };
    link.close().await;
    result
}

async fn exchange(
    link: &mut Link,
    arena: Arena,
    teams: bool,
    mut input: watch::Receiver<Command>,
    output: &watch::Sender<Update>,
) -> Result<()> {
    let mut hello = Vec::new();
    ClientMessage::Hello {
        protocol_version: if teams { SQUAD_VERSION } else { VERSION },
    }
    .encode(&mut hello);
    let seat = timeout(TIMEOUT, async {
        link.send(&hello).await?;
        let ServerMessage::Welcome { player_id, .. } = ServerMessage::decode(&link.recv().await?)?
        else {
            bail!("Welcome がありません")
        };
        Ok::<_, anyhow::Error>(usize::from(player_id.0))
    })
    .await??;
    let mut deadline = Instant::now() + TIMEOUT;
    let mut keep_alive = Instant::now();
    let mut probe = Probe::new(keep_alive);
    loop {
        tokio::select! {
            _ = sleep_until(deadline) => bail!("試合の更新が途絶えました"),
            // 描画の準備やフレーム落ちで入力が止まっても、前の操作を再送しない。
            _ = sleep_until(keep_alive) => {
                let ping = probe.ping(Instant::now());
                link.send_latest(&ping).await?;
                keep_alive = Instant::now() + KEEP_ALIVE;
            }
            result = input.changed() => {
                if result.is_err() {return Ok(())}
                let bytes = input.borrow_and_update().encode();
                if !link.send_latest(&bytes).await? { probe.skipped(); }
            }
            data = link.recv() => {
                let bytes = data?;
                // Link が検査済みの Pong は、試合状態の受信期限を延長しない。
                if bytes.len() == PONG_LEN {
                    if let ServerMessage::Pong {seq,client_time_us,..} = ServerMessage::decode(&bytes)? {
                        probe.pong(seq,client_time_us,Instant::now());
                    }
                    continue;
                }
                let state = State::decode(&bytes)?;
                if state.game.is_squad() != teams || seat >= state.game.fighters().len() {
                    bail!("選んだ人数と異なる試合を受信しました");
                }
                if state.arena != arena {
                    bail!("選んだマップと異なる試合を受信しました");
                }
                let finished = terminal(&state);
                output.send_replace(Update::Frame(seat, Arc::new(state),probe.frame(Instant::now())));
                if finished {
                    return Ok(());
                }
                deadline = Instant::now() + TIMEOUT;
            }
        }
    }
}
