//! デスクトップと計測ボットで共用する Realtime SFU の接続処理。
pub mod rtc;
pub mod signaling;

use anyhow::{Context, Result, bail, ensure};
use bytes::Bytes;
use edge_shared::{
    constants::{MAX_PLAYERS, PROTOCOL_VERSION, TICK_RATES_HZ},
    protocol::{ClientMessage, ServerMessage},
};
use futures_util::SinkExt;
use rtc::{Peer, Pipe};
use signaling::Signal;
use std::time::Duration;
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async_with_config, tungstenite::Message,
};

pub const SETUP_TIMEOUT: Duration = Duration::from_secs(30);

// 連番が周回したときも、前後を一意に決められない半周先は無視する。
#[derive(Default)]
pub struct Sequence(Option<u32>);

impl Sequence {
    pub fn advance(&mut self, value: u32) -> bool {
        if self
            .0
            .is_some_and(|prev| !(1..1 << 31).contains(&value.wrapping_sub(prev)))
        {
            return false;
        }
        self.0 = Some(value);
        true
    }
}

enum Phase {
    Hello,
    Welcome,
    Playing,
}

pub struct Link {
    control: WebSocketStream<MaybeTlsStream<TcpStream>>,
    pipe: Option<Pipe>,
    local: bool,
    phase: Phase,
    last_tick: Sequence,
}

impl Link {
    /// UDP が使えない場合は接続エラー。計測経路を黙って切り替えない。
    pub async fn connect(url: &str) -> Result<Self> {
        timeout(SETUP_TIMEOUT, Self::negotiate(url))
            .await
            .context("Realtime 接続がタイムアウトしました")?
    }

    async fn negotiate(url: &str) -> Result<Self> {
        let (mut control, _) =
            connect_async_with_config(url, Some(signaling::config()), true).await?;
        let Signal::Offer {
            local,
            reserved,
            sdp,
        } = Signal::read(&mut control).await?
        else {
            bail!("SFU のオファーがありません")
        };
        if local {
            signaling::check_local_sdp(&sdp)?;
        }
        let mut peer = Peer::new(local, reserved).await?;
        Signal::Answer {
            sdp: peer.answer(sdp).await?,
        }
        .send(&mut control)
        .await?;
        peer.connected().await?;
        Signal::Connected.send(&mut control).await?;
        let Signal::Allocate { id } = Signal::read(&mut control).await? else {
            bail!("チャンネルの割り当てがありません")
        };
        let pipe = peer.channel(id).await?;
        Signal::Ready.send(&mut control).await?;
        Ok(Self {
            control,
            pipe: Some(pipe),
            local,
            phase: Phase::Hello,
            last_tick: Sequence::default(),
        })
    }

    /// 接続先が通知したローカル SFU と実 SFU の区別。
    pub fn is_local(&self) -> bool {
        self.local
    }

    pub async fn send(&mut self, bytes: &[u8]) -> Result<()> {
        let pipe = self.pipe.as_ref().context("接続は終了しています")?;
        match (&self.phase, ClientMessage::decode(bytes)?) {
            (
                Phase::Hello,
                ClientMessage::Hello {
                    protocol_version: PROTOCOL_VERSION,
                },
            ) => {
                self.control
                    .send(Message::Binary(Bytes::copy_from_slice(bytes)))
                    .await?;
                self.phase = Phase::Welcome;
                Ok(())
            }
            (Phase::Playing, ClientMessage::Input(_) | ClientMessage::Ping { .. }) => {
                pipe.send(bytes).await
            }
            _ => bail!("接続状態に合わない送信です"),
        }
    }

    pub async fn recv(&mut self) -> Result<Bytes> {
        let pipe = self.pipe.as_mut().context("接続は終了しています")?;
        match self.phase {
            Phase::Hello => bail!("受信には Hello の送信が必要です"),
            Phase::Welcome => {
                let Message::Binary(bytes) = signaling::next(&mut self.control).await? else {
                    bail!("Welcome がありません")
                };
                ensure!(valid_welcome(&bytes), "Welcome が不正です");
                self.phase = Phase::Playing;
                return Ok(bytes);
            }
            Phase::Playing => {}
        }
        loop {
            let bytes = tokio::select! {
                msg = signaling::next(&mut self.control) => {
                    msg?;
                    bail!("参加後の制御メッセージが不正です")
                }
                bytes = pipe.recv() => bytes?,
            };
            match ServerMessage::decode(&bytes)? {
                ServerMessage::Snapshot(s) => {
                    if !self.last_tick.advance(s.tick) {
                        continue;
                    }
                }
                ServerMessage::Pong { .. } => {}
                ServerMessage::Welcome { .. } => bail!("重複した Welcome です"),
            }
            return Ok(bytes);
        }
    }

    pub async fn close(&mut self) {
        // 制御側が応答しない場合も、同時に SCTP と UDP を解放する。
        if let Some(pipe) = self.pipe.take() {
            let _ = tokio::join!(
                timeout(Duration::from_secs(1), self.control.close(None)),
                timeout(Duration::from_secs(2), pipe.close()),
            );
        }
    }
}

pub fn valid_welcome(bytes: &[u8]) -> bool {
    matches!(ServerMessage::decode(bytes), Ok(ServerMessage::Welcome {
        protocol_version: PROTOCOL_VERSION, player_id, tick_hz, max_players
    }) if (1..=MAX_PLAYERS).contains(&usize::from(max_players))
        && player_id.0 < u16::from(max_players) && TICK_RATES_HZ.contains(&u32::from(tick_hz)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_accepts_wrap_and_rejects_stale_values() {
        let mut seq = Sequence::default();
        assert!(seq.advance(u32::MAX));
        assert!(seq.advance(0));
        assert!(!seq.advance(0));
        assert!(!seq.advance(u32::MAX));
        assert!(!seq.advance(1 << 31));
        assert!(seq.advance(1));
    }
}
