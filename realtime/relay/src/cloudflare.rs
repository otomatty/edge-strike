//! Cloudflare Realtime SFU の Connection API。アプリの資格情報はここだけで使う。
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use edge_realtime::rtc::CHANNEL;
use reqwest::{
    Client, Method,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue},
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone)]
pub struct Api {
    client: Client,
    base: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Response {
    error_code: Option<String>,
    session_id: Option<String>,
    session_description: Option<Description>,
    data_channel: Option<Channel>,
    #[serde(default)]
    data_channels: Vec<Channel>,
}

#[derive(Deserialize)]
struct Description {
    r#type: String,
    sdp: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Channel {
    error_code: Option<String>,
    data_channel_name: Option<String>,
    id: Option<u16>,
    ordered: Option<bool>,
    max_retransmits: Option<u16>,
    max_packet_life_time: Option<u16>,
    can_reply: Option<bool>,
}

fn identifier(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

impl Api {
    pub fn new(app: &str, secret: &str) -> Result<Self> {
        ensure!(
            identifier(app) && !secret.is_empty() && !secret.contains(char::is_whitespace),
            "SFU のアプリ設定が不正です"
        );
        let mut token = HeaderValue::from_str(&format!("Bearer {secret}"))?;
        token.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, token);
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        let client = Client::builder()
            .default_headers(headers)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(6))
            .build()?;
        Ok(Self {
            client,
            base: format!("https://rtc.live.cloudflare.com/v1/apps/{app}/sessions"),
        })
    }

    async fn call(&self, method: Method, path: &str, data: Option<Value>) -> Result<Response> {
        let mut request = self.client.request(method, format!("{}/{path}", self.base));
        if let Some(data) = data {
            request = request.json(&data);
        }
        let response = request.send().await.map_err(reqwest::Error::without_url)?;
        ensure!(
            response.status().is_success(),
            "Realtime API の HTTP エラー ({})",
            response.status()
        );
        let response: Response = response.json().await.map_err(reqwest::Error::without_url)?;
        ensure!(
            response.error_code.is_none(),
            "Realtime API が操作を拒否しました"
        );
        Ok(response)
    }

    pub async fn start(&self) -> Result<(Session, u16, String)> {
        let response = self.call(Method::POST, "new", None).await?;
        let id = response
            .session_id
            .filter(|s| identifier(s))
            .context("SFU のセッション ID が不正です")?;
        let session = Session {
            api: self.clone(),
            id,
            allocated: None,
        };
        let response = session
            .call(
                Method::POST,
                "datachannels/establish",
                json!({"dataChannel":{"location":"remote","dataChannelName":"server-events"}}),
            )
            .await?;
        let channel = response
            .data_channel
            .context("SFU の予約チャンネルがありません")?;
        ensure!(
            channel.error_code.is_none()
                && channel.data_channel_name.as_deref() == Some("server-events"),
            "SFU の予約チャンネルが不正です"
        );
        let reserved = channel
            .id
            .filter(|id| *id < u16::MAX)
            .context("予約 ID が不正です")?;
        let offer = response
            .session_description
            .filter(|o| o.r#type == "offer" && !o.sdp.is_empty())
            .context("SFU のオファーが不正です")?;
        Ok((session, reserved, offer.sdp))
    }
}

// 1プレイヤー専用。参加者が他のセッションや購読先を指定することはできない。
pub struct Session {
    api: Api,
    id: String,
    allocated: Option<u16>,
}

impl Session {
    async fn call(&self, method: Method, path: &str, data: Value) -> Result<Response> {
        self.api
            .call(method, &format!("{}/{path}", self.id), Some(data))
            .await
    }

    pub async fn answer(&mut self, sdp: String) -> Result<()> {
        self.call(
            Method::PUT,
            "renegotiate",
            json!({"sessionDescription":{"type":"answer","sdp":sdp}}),
        )
        .await?;
        Ok(())
    }

    pub async fn allocate(&mut self, publisher: Option<&Session>) -> Result<u16> {
        let mut policy = json!({"dataChannelName":CHANNEL,"ordered":false,"maxRetransmits":0});
        if let Some(source) = publisher {
            ensure!(source.allocated.is_some(), "送信元の割り当てが未確定です");
            policy["location"] = json!("remote");
            policy["sessionId"] = json!(source.id);
            policy["canReply"] = json!(true);
        } else {
            policy["location"] = json!("local");
        }
        let response = self
            .call(
                Method::POST,
                "datachannels/new",
                json!({"dataChannels":[policy]}),
            )
            .await?;
        let [channel] = response.data_channels.as_slice() else {
            anyhow::bail!("割り当て結果の数が一致しません")
        };
        ensure!(
            channel.error_code.is_none(),
            "チャンネルの割り当てに失敗しました"
        );
        let id = channel
            .id
            .filter(|id| (1..u16::MAX).contains(id))
            .context("チャンネル ID が不正です")?;
        self.allocated = Some(id);
        ensure!(
            channel.data_channel_name.as_deref() == Some(CHANNEL)
                && channel.ordered != Some(true)
                && channel.max_retransmits.is_none_or(|r| r == 0)
                && channel.max_packet_life_time.is_none()
                && (publisher.is_none() || channel.can_reply != Some(false)),
            "SFU の配信条件が一致しません"
        );
        Ok(id)
    }

    pub async fn close(&mut self) -> Result<()> {
        if let Some(id) = self.allocated {
            let response = self
                .call(
                    Method::PUT,
                    "datachannels/close",
                    json!({"dataChannels":[{"id":id}]}),
                )
                .await?;
            ensure!(
                matches!(response.data_channels.as_slice(), [c] if c.id == Some(id) && c.error_code.is_none()),
                "チャンネルの解放を確認できません"
            );
            self.allocated = None;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
