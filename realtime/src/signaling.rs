//! WebSocket で交換する接続手順。SFU のアプリ資格情報とセッション ID は含めない。
use anyhow::{Context, Result, bail, ensure};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{Message, protocol::WebSocketConfig},
};

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Signal {
    Offer {
        local: bool,
        reserved: u16,
        sdp: String,
    },
    Answer {
        sdp: String,
    },
    Connected,
    Allocate {
        id: u16,
    },
    Ready,
}

impl Signal {
    pub async fn send<S: AsyncRead + AsyncWrite + Unpin>(
        &self,
        socket: &mut WebSocketStream<S>,
    ) -> Result<()> {
        socket
            .send(Message::text(serde_json::to_string(self)?))
            .await?;
        Ok(())
    }

    pub async fn read<S: AsyncRead + AsyncWrite + Unpin>(
        socket: &mut WebSocketStream<S>,
    ) -> Result<Self> {
        let Message::Text(text) = next(socket).await? else {
            bail!("接続手順の途中で予期しないデータを受信しました")
        };
        serde_json::from_str(&text).map_err(|_| anyhow::anyhow!("接続手順の形式が不正です"))
    }
}

pub fn config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(64 * 1024))
        .max_frame_size(Some(64 * 1024))
}

pub async fn next<S: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut WebSocketStream<S>,
) -> Result<Message> {
    loop {
        match socket
            .next()
            .await
            .context("WebSocket が切断されました")??
        {
            Message::Ping(_) => socket.flush().await?,
            Message::Pong(_) => {}
            Message::Close(frame) => match frame {
                Some(frame) => bail!("WebSocket 終了 ({})", frame.code),
                None => bail!("WebSocket 終了"),
            },
            other => return Ok(other),
        }
    }
}

// ローカルの相手が指定したアドレスへ外部通信を行わない。
pub fn check_local_sdp(sdp: &str) -> Result<()> {
    let mut found = false;
    for line in sdp.lines().filter(|line| line.starts_with("a=candidate:")) {
        let mut parts = line.split_ascii_whitespace();
        ensure!(
            parts.nth(4) == Some("127.0.0.1"),
            "ローカル接続の候補が不正です"
        );
        found = true;
    }
    ensure!(found, "ローカル接続の候補がありません");
    Ok(())
}
