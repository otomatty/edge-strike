//! 参加者ごとに中継側とクライアント側の2つの SFU セッションを作る。
use std::future::pending;

use anyhow::{Result, bail, ensure};
use edge_realtime::{
    rtc::{Peer, Pipe},
    signaling::{Signal, check_local_sdp},
};

use crate::{
    Control,
    cloudflare::{Api, Session},
};

enum Endpoint {
    Local(Peer),
    Cloud(Session),
}

impl Endpoint {
    async fn open(api: Option<&Api>) -> Result<(Self, u16, String)> {
        if let Some(api) = api {
            let (session, id, sdp) = api.start().await?;
            Ok((Self::Cloud(session), id, sdp))
        } else {
            let mut peer = Peer::new(true, 0).await?;
            let sdp = peer.offer().await?;
            Ok((Self::Local(peer), 0, sdp))
        }
    }

    async fn answer(&mut self, sdp: String) -> Result<()> {
        match self {
            Self::Local(peer) => {
                check_local_sdp(&sdp)?;
                peer.accept(sdp).await?;
                peer.connected().await
            }
            Self::Cloud(session) => session.answer(sdp).await,
        }
    }
}

#[derive(Default)]
pub struct Sessions {
    // 途中失敗のときも、採番済みのチャンネルを後から閉じられるようにする。
    cloud: Option<(Session, Session)>,
    local: Option<(Pipe, Pipe)>,
}

impl Sessions {
    pub async fn negotiate(&mut self, api: Option<&Api>, control: &mut Control) -> Result<Pipe> {
        let local = api.is_none();
        let (mut publisher, reserved, offer) = Endpoint::open(api).await?;
        let mut bridge = Peer::new(local, reserved).await?;
        publisher.answer(bridge.answer(offer).await?).await?;
        bridge.connected().await?;

        let (mut subscriber, reserved, sdp) = Endpoint::open(api).await?;
        Signal::Offer {
            local,
            reserved,
            sdp,
        }
        .send(control)
        .await?;
        let Signal::Answer { sdp } = Signal::read(control).await? else {
            bail!("SDP 応答がありません")
        };
        subscriber.answer(sdp).await?;
        ensure!(
            matches!(Signal::read(control).await?, Signal::Connected),
            "接続完了の通知がありません"
        );

        // 両端が接続してから、公開 → 購読の順で割り当てる。
        let (tx_id, rx_id) = match (publisher, subscriber) {
            (Endpoint::Cloud(tx), Endpoint::Cloud(rx)) => {
                let (tx, rx) = self.cloud.insert((tx, rx));
                let tx_id = tx.allocate(None).await?;
                let rx_id = rx.allocate(Some(tx)).await?;
                (tx_id, rx_id)
            }
            (Endpoint::Local(tx), Endpoint::Local(rx)) => {
                // 異なる ID を使い、同一 ID を仮定した実装を検出する。
                self.local = Some(tokio::try_join!(tx.channel(3), rx.channel(4))?);
                (3, 4)
            }
            _ => bail!("SFU 接続先が一致しません"),
        };
        let pipe = bridge.channel(tx_id).await?;
        Signal::Allocate { id: rx_id }.send(control).await?;
        ensure!(
            matches!(Signal::read(control).await?, Signal::Ready),
            "購読準備が完了しませんでした"
        );
        Ok(pipe)
    }

    pub async fn forward_local(&mut self) -> Result<()> {
        let Some((tx, rx)) = &mut self.local else {
            return pending().await;
        };
        loop {
            tokio::select! {
                bytes = tx.recv() => { rx.forward_lossy(&bytes?).await?; }
                bytes = rx.recv() => { tx.forward_lossy(&bytes?).await?; }
            }
        }
    }

    pub async fn close(&mut self) {
        if let Some((mut tx, mut rx)) = self.cloud.take() {
            // どちらかが失敗しても両端の解放を試みる。
            let (a, b) = tokio::join!(rx.close(), tx.close());
            if a.is_err() || b.is_err() {
                eprintln!("SFU チャンネルの解放を確認できませんでした");
            }
        }
    }
}
