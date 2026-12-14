//! Realtime SFU の1セッションに対応するネイティブ WebRTC 端点。

use anyhow::{Context, Result, bail, ensure};
use bytes::{Bytes, BytesMut};
use std::sync::Arc;
use tokio::sync::watch;
use webrtc::{
    data_channel::{DataChannel, DataChannelEvent, RTCDataChannelInit, RTCDataChannelState},
    error::Error as RtcError,
    peer_connection::{
        PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCIceGatheringState,
        RTCPeerConnectionState as State, RTCSessionDescription,
    },
};

pub const CHANNEL: &str = "edge-state-v1";
pub const MAX_BYTES: usize = 1024;

struct Events {
    gathered: watch::Sender<bool>,
    state: watch::Sender<State>,
}

#[async_trait::async_trait]
impl PeerConnectionEventHandler for Events {
    async fn on_ice_gathering_state_change(&self, state: RTCIceGatheringState) {
        if state == RTCIceGatheringState::Complete {
            self.gathered.send_replace(true);
        }
    }

    async fn on_connection_state_change(&self, state: State) {
        self.state.send_replace(state);
    }
}

pub struct Peer {
    pc: Arc<dyn PeerConnection>,
    closed: bool,
    reserved: u16,
    events: Arc<dyn DataChannel>,
    gathered: watch::Receiver<bool>,
    state: watch::Receiver<State>,
}

impl Drop for Peer {
    fn drop(&mut self) {
        // ハンドシェイクが途中でキャンセルされた場合も UDP とドライバーを閉じる。
        if !self.closed
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let pc = self.pc.clone();
            runtime.spawn(async move {
                let _ = pc.close().await;
            });
        }
    }
}

fn finished(state: &State) -> bool {
    matches!(state, State::Failed | State::Disconnected | State::Closed)
}

impl Peer {
    pub async fn new(local: bool, reserved: u16) -> Result<Self> {
        Self::with_buffer_limit(local, reserved, 16 * MAX_BYTES).await
    }

    async fn with_buffer_limit(local: bool, reserved: u16, limit: usize) -> Result<Self> {
        ensure!(reserved < u16::MAX, "予約チャンネルの ID が不正です");
        let (gather_tx, gathered) = watch::channel(false);
        let (state_tx, state) = watch::channel(State::New);
        let bind = if local { "127.0.0.1:0" } else { "0.0.0.0:0" };
        let pc = PeerConnectionBuilder::new()
            .with_udp_addrs(vec![bind.to_owned()])
            .with_data_channel_send_buffer_limit(limit)
            .with_handler(Arc::new(Events {
                gathered: gather_tx,
                state: state_tx,
            }))
            .build()
            .await?;
        // SCTP の開始には、オファーと応答の両側で先にチャンネルを作る必要がある。
        let events = pc
            .create_data_channel(
                "server-events",
                Some(RTCDataChannelInit {
                    negotiated: Some(reserved),
                    ordered: true,
                    ..Default::default()
                }),
            )
            .await?;
        let peer = Self {
            pc: Arc::new(pc),
            closed: false,
            reserved,
            gathered,
            events,
            state,
        };
        Ok(peer)
    }

    async fn describe(&mut self, description: RTCSessionDescription) -> Result<String> {
        self.pc.set_local_description(description).await?;
        self.gathered.wait_for(|v| *v).await?;
        Ok(self
            .pc
            .local_description()
            .await
            .context("ローカル SDP がありません")?
            .sdp)
    }

    // ローカルの SFU が送るオファー。Cloudflare を使う場合は establish から受け取る。
    pub async fn offer(&mut self) -> Result<String> {
        let offer = self.pc.create_offer(None).await?;
        self.describe(offer).await
    }

    pub async fn answer(&mut self, offer: String) -> Result<String> {
        self.pc
            .set_remote_description(RTCSessionDescription::offer(offer)?)
            .await?;
        let answer = self.pc.create_answer(None).await?;
        self.describe(answer).await
    }

    pub async fn accept(&self, answer: String) -> Result<()> {
        self.pc
            .set_remote_description(RTCSessionDescription::answer(answer)?)
            .await?;
        Ok(())
    }

    pub async fn connected(&mut self) -> Result<()> {
        let state = *self
            .state
            .wait_for(|s| *s == State::Connected || finished(s))
            .await?;
        ensure!(state == State::Connected, "WebRTC に接続できません");
        // Connected の直後は SCTP の初期化がまだ終わっていないことがある。
        ensure!(
            self.events.ready_state().await? == RTCDataChannelState::Open
                || matches!(self.events.poll().await, Some(DataChannelEvent::OnOpen)),
            "SCTP を初期化できません"
        );
        Ok(())
    }

    // ID はセッションごとに異なる。予約された server-events は試合データに使わない。
    pub async fn channel(self, id: u16) -> Result<Pipe> {
        ensure!(
            (1..u16::MAX).contains(&id) && id != self.reserved,
            "DataChannel ID の範囲外"
        );
        let channel = self
            .pc
            .create_data_channel(
                CHANNEL,
                Some(RTCDataChannelInit {
                    negotiated: Some(id),
                    ordered: false,
                    max_retransmits: Some(0),
                    ..Default::default()
                }),
            )
            .await?;
        // SCTP が既に開いている場合は、作成時に Open になり通知が来ないことがある。
        ensure!(
            channel.ready_state().await? == RTCDataChannelState::Open
                || matches!(channel.poll().await, Some(DataChannelEvent::OnOpen)),
            "DataChannel を開けません"
        );
        Ok(Pipe {
            peer: self,
            channel,
        })
    }
}

pub struct Pipe {
    peer: Peer,
    channel: Arc<dyn DataChannel>,
}

impl Pipe {
    pub async fn close(mut self) {
        // 失敗またはキャンセルされた場合だけ Drop で再度終了を試みる。
        self.peer.closed = self.peer.pc.close().await.is_ok();
    }

    fn payload(bytes: &[u8]) -> Result<BytesMut> {
        ensure!(
            !bytes.is_empty() && bytes.len() <= MAX_BYTES,
            "DataChannel 送信長が不正です"
        );
        Ok(BytesMut::from(bytes))
    }

    pub async fn send(&self, bytes: &[u8]) -> Result<()> {
        self.channel.try_send(Self::payload(bytes)?).await?;
        Ok(())
    }

    /// 中継専用。古い状態や期限のある応答を、空きを待って送り直さない。
    /// 送信元の送信件数とバイト数は通常の send で受理を確認してから集計する。
    /// 送信枠の不足で破棄した場合は false を返す。
    pub async fn forward_lossy(&self, bytes: &[u8]) -> Result<bool> {
        match self.channel.try_send(Self::payload(bytes)?).await {
            Ok(()) => Ok(true),
            Err(RtcError::ErrSendBufferFull) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn recv(&mut self) -> Result<Bytes> {
        loop {
            let event = tokio::select! {
                event = self.channel.poll() => event,
                _ = self.peer.state.wait_for(finished) => bail!("WebRTC が切断されました"),
            };
            match event {
                Some(DataChannelEvent::OnOpen) => continue,
                Some(DataChannelEvent::OnMessage(msg)) => {
                    ensure!(
                        !msg.is_string && (1..=MAX_BYTES).contains(&msg.data.len()),
                        "DataChannel のメッセージが不正です"
                    );
                    return Ok(msg.data.freeze());
                }
                Some(
                    DataChannelEvent::OnBufferedAmountHigh | DataChannelEvent::OnBufferedAmountLow,
                ) => {}
                _ => bail!("DataChannel が切断されました"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::time::timeout;

    #[tokio::test]
    async fn congested_relay_drops_one_frame_and_recovers_without_hiding_a_close() -> Result<()> {
        timeout(Duration::from_secs(8), async {
            // 実際の SCTP で最初の4バイトが未確認の間だけ送信枠を使い切る。
            let mut relay = Peer::with_buffer_limit(true, 0, 4).await?;
            let mut peer = Peer::new(true, 0).await?;
            let offer = peer.offer().await?;
            peer.accept(relay.answer(offer).await?).await?;
            tokio::try_join!(relay.connected(), peer.connected())?;
            let (relay, mut peer) = tokio::try_join!(relay.channel(3), peer.channel(3))?;

            assert!(relay.forward_lossy(b"old1").await?);
            let error = relay.send(b"full").await.unwrap_err();
            assert!(matches!(
                error.downcast_ref::<RtcError>(),
                Some(RtcError::ErrSendBufferFull)
            ));
            assert!(!relay.forward_lossy(b"skip").await?);
            assert_eq!(peer.recv().await?, b"old1"[..]);
            relay.channel.writable().await?;
            assert!(relay.forward_lossy(b"new2").await?);
            assert_eq!(peer.recv().await?, b"new2"[..]);

            assert!(relay.forward_lossy(&[]).await.is_err());
            assert!(relay.forward_lossy(&[0; MAX_BYTES + 1]).await.is_err());
            relay.channel.close().await?;
            assert!(relay.forward_lossy(b"stop").await.is_err());
            Ok(())
        })
        .await?
    }

    #[tokio::test]
    async fn negotiates_after_connection_and_exchanges_binary_messages() -> Result<()> {
        timeout(Duration::from_secs(8), async {
            let mut publisher = Peer::new(true, 0).await?;
            let mut sfu = Peer::new(true, 0).await?;
            let offer = sfu.offer().await?;
            let answer = publisher.answer(offer).await?;
            sfu.accept(answer).await?;
            timeout(Duration::from_secs(3), async {
                tokio::try_join!(sfu.connected(), publisher.connected())
            })
            .await
            .context("SCTP 待機")??;
            let (mut sfu, mut publisher) = timeout(Duration::from_secs(2), async {
                tokio::try_join!(sfu.channel(3), publisher.channel(3))
            })
            .await
            .context("チャンネル開始")??;
            publisher.send(b"out").await?;
            assert_eq!(
                timeout(Duration::from_secs(1), sfu.recv())
                    .await
                    .context("SFU 受信")??,
                b"out"[..]
            );
            sfu.send(b"in").await?;
            assert_eq!(
                timeout(Duration::from_secs(1), publisher.recv())
                    .await
                    .context("端点受信")??,
                b"in"[..]
            );
            assert!(publisher.send(&[0; MAX_BYTES + 1]).await.is_err());
            Ok(())
        })
        .await?
    }
}
