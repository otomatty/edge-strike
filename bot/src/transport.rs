//! 既存のアプリ用バイナリを両経路でそのまま使う。経路間の自動切り替えは行わない。
use clap::ValueEnum;
use edge_realtime::Link;
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async_with_config,
    tungstenite::{Bytes, Message},
};

use crate::{record::Kind, session::error};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Transport {
    Websocket,
    Realtime,
}

pub enum Socket {
    Direct(Box<WebSocketStream<MaybeTlsStream<TcpStream>>>),
    Realtime(Box<Link>),
}

impl Socket {
    pub async fn connect(route: Transport, url: &str) -> Result<Self, Kind> {
        match route {
            Transport::Websocket => {
                let (socket, _) = timeout(
                    Duration::from_secs(10),
                    connect_async_with_config(url, None, true),
                )
                .await
                .map_err(|_| error("接続がタイムアウトしました"))?
                .map_err(|err| error(format!("WebSocket 接続に失敗しました ({err})")))?;
                Ok(Self::Direct(Box::new(socket)))
            }
            Transport::Realtime => Link::connect(url)
                .await
                .map(|link| Self::Realtime(Box::new(link)))
                .map_err(|err| error(format!("Realtime 接続に失敗しました ({err})"))),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Direct(_) => "WebSocket 直結",
            Self::Realtime(link) if link.is_local() => "WebRTC DataChannel（ローカル SFU）",
            Self::Realtime(_) => "WebRTC DataChannel（Cloudflare Realtime SFU）",
        }
    }

    pub async fn send(&mut self, bytes: Vec<u8>) -> Result<(), Kind> {
        match self {
            Self::Direct(socket) => socket
                .send(Message::Binary(bytes.into()))
                .await
                .map_err(|err| error(format!("送信に失敗しました ({err})"))),
            Self::Realtime(link) => link
                .send(&bytes)
                .await
                .map_err(|err| error(format!("Realtime 送信に失敗しました ({err})"))),
        }
    }

    pub async fn receive(&mut self) -> Result<Option<Bytes>, Kind> {
        let socket = match self {
            Self::Direct(ws) => ws,
            Self::Realtime(link) => {
                return link
                    .recv()
                    .await
                    .map(Some)
                    .map_err(|err| error(format!("Realtime 受信に失敗しました ({err})")));
            }
        };
        match socket.next().await {
            Some(Ok(Message::Binary(bytes))) => Ok(Some(bytes)),
            Some(Ok(Message::Close(frame))) => {
                let detail = frame.map_or_else(
                    || "サーバーから切断されました".into(),
                    |frame| {
                        format!(
                            "サーバーから切断されました ({} {})",
                            frame.code, frame.reason
                        )
                    },
                );
                Err(Kind::Closed(detail))
            }
            None => Err(Kind::Closed("受信が終了しました".into())),
            Some(Err(err)) => Err(error(format!("受信に失敗しました ({err})"))),
            Some(Ok(Message::Ping(_))) => {
                // Tungstenite が用意した WebSocket の Pong を送信する。
                socket
                    .flush()
                    .await
                    .map_err(|err| error(format!("Pong を送信できませんでした ({err})")))?;
                Ok(None)
            }
            Some(Ok(Message::Pong(_))) => Ok(None),
            Some(Ok(_)) => Err(error("バイナリ以外のデータを受信しました")),
        }
    }

    pub async fn close(&mut self) {
        match self {
            Self::Realtime(link) => link.close().await,
            Self::Direct(socket) => {
                let _ = timeout(Duration::from_secs(1), async {
                    SinkExt::close(socket.as_mut()).await?;
                    while let Some(Ok(message)) = socket.next().await {
                        if message.is_close() {
                            break;
                        }
                    }
                    Ok::<(), tokio_tungstenite::tungstenite::Error>(())
                })
                .await;
            }
        }
    }
}
