//! デスクトップと計測ボットで共用する Realtime SFU の接続処理。
mod endpoint;
pub use endpoint::Endpoint;
mod protocol;
pub use protocol::Mode;
pub mod rtc;
pub mod signaling;

use anyhow::{Context, Result, bail, ensure};
use bytes::Bytes;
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
    discarded_state_bytes: u64,
    mode: Mode,
}

impl Link {
    /// UDP が使えない場合は接続エラー。計測経路を黙って切り替えない。
    pub async fn connect(url: &str) -> Result<Self> {
        Self::connect_for(url, Mode::Benchmark).await
    }

    pub async fn connect_for(url: &str, mode: Mode) -> Result<Self> {
        timeout(SETUP_TIMEOUT, Self::negotiate(url, mode))
            .await
            .context("Realtime 接続がタイムアウトしました")?
    }

    async fn negotiate(url: &str, mode: Mode) -> Result<Self> {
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
            ensure!(
                control.get_ref().get_ref().peer_addr()?.ip().is_loopback(),
                "ローカル SFU を指定できるのは同じ PC の中継だけです"
            );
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
            discarded_state_bytes: 0,
            mode,
        })
    }

    /// 接続先が通知したローカル SFU と実 SFU の区別。
    pub fn is_local(&self) -> bool {
        self.local
    }

    /// 受信間隔には含めず、SFU の送出量には含める重複・旧状態の合計。
    pub fn discarded_state_bytes(&self) -> u64 {
        self.discarded_state_bytes
    }

    pub async fn send(&mut self, bytes: &[u8]) -> Result<()> {
        let pipe = self.pipe.as_ref().context("接続は終了しています")?;
        match self.phase {
            Phase::Hello => {
                ensure!(
                    Mode::hello(bytes)? == self.mode,
                    "指定した形式の Hello が必要です"
                );
                self.control
                    .send(Message::Binary(Bytes::copy_from_slice(bytes)))
                    .await?;
                self.phase = Phase::Welcome;
                Ok(())
            }
            Phase::Playing => {
                self.mode.input_seq(bytes)?;
                pipe.send(bytes).await
            }
            _ => bail!("接続状態に合わない送信です"),
        }
    }

    /// 連番と押下回数を次回にも載せる対戦用。送信枠が満杯なら、古い入力を
    /// 再送せず false を返す。計測用の送信、接続処理と実際の通信エラーは区別する。
    pub async fn send_latest(&mut self, bytes: &[u8]) -> Result<bool> {
        ensure!(
            matches!(self.phase, Phase::Playing) && self.mode != Mode::Benchmark,
            "対戦の開始後にだけ最新の操作を送れます"
        );
        self.mode.input_seq(bytes)?;
        let pipe = self.pipe.as_ref().context("接続は終了しています")?;
        pipe.forward_lossy(bytes).await
    }

    pub async fn recv(&mut self) -> Result<Bytes> {
        let pipe = self.pipe.as_mut().context("接続は終了しています")?;
        match self.phase {
            Phase::Hello => bail!("受信には Hello の送信が必要です"),
            Phase::Welcome => {
                let Message::Binary(bytes) = signaling::next(&mut self.control).await? else {
                    bail!("Welcome がありません")
                };
                ensure!(self.mode.valid_welcome(&bytes), "Welcome が不正です");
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
            if let Some(tick) = self.mode.state_tick(&bytes)?
                && !self.last_tick.advance(tick)
            {
                self.discarded_state_bytes += bytes.len() as u64;
                continue;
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
