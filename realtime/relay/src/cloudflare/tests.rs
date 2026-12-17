use super::*;
use edge_realtime::rtc::Peer;
use edge_shared::protocol::{ClientMessage, ServerMessage};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

// 実際の HTTP リクエストをループバックで確認する。資格情報は使い捨てのテスト値。
async fn request(server: &TcpListener, operation: &str, response: Value) -> Result<Option<Value>> {
    let mut socket = BufReader::new(server.accept().await?.0);
    let mut line = String::new();
    socket.read_line(&mut line).await?;
    assert_eq!(line, format!("{operation} HTTP/1.1\r\n"));
    let mut auth = false;
    let mut length = 0;
    loop {
        line.clear();
        ensure!(socket.read_line(&mut line).await? > 0, "予期しない切断");
        if line == "\r\n" {
            break;
        }
        let line = line.trim().to_ascii_lowercase();
        if line == "authorization: bearer test-only" {
            auth = true;
        }
        if let Some(size) = line.strip_prefix("content-length: ") {
            length = size.parse()?;
        }
    }
    assert!(auth);
    let mut body = vec![0; length];
    socket.read_exact(&mut body).await?;
    let received = (!body.is_empty())
        .then(|| serde_json::from_slice(&body))
        .transpose()?;
    let body = response.to_string();
    let reply = format!(
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    socket.get_mut().write_all(reply.as_bytes()).await?;
    Ok(received)
}

async fn exchange(
    server: &TcpListener,
    operation: &str,
    expected: Option<Value>,
    response: Value,
) -> Result<()> {
    assert_eq!(request(server, operation, response).await?, expected);
    Ok(())
}

async fn setup(server: &TcpListener, id: &str, offer: &str) -> Result<String> {
    exchange(server, "POST /new", None, json!({"sessionId":id})).await?;
    exchange(server, &format!("POST /{id}/datachannels/establish"),
        Some(json!({"dataChannel":{"location":"remote","dataChannelName":"server-events"}})),
        json!({"dataChannel":{"id":0,"dataChannelName":"server-events"},"sessionDescription":{"type":"offer","sdp":offer}})).await?;
    let answer = request(server, &format!("PUT /{id}/renegotiate"), json!({}))
        .await?
        .context("SDP 応答の本文がありません")?;
    let sdp = answer["sessionDescription"]["sdp"]
        .as_str()
        .context("SDP がありません")?;
    assert_eq!(
        answer,
        json!({"sessionDescription":{"type":"answer","sdp":sdp}})
    );
    Ok(sdp.to_owned())
}

async fn allocate(server: &TcpListener, reject: bool) -> Result<()> {
    exchange(server, "POST /player1/datachannels/new",
        Some(json!({"dataChannels":[{"location":"local","dataChannelName":CHANNEL,"ordered":false,"maxRetransmits":0}]})),
        json!({"dataChannels":[{"id":3,"location":"local","dataChannelName":CHANNEL}]})).await?;
    let response = if reject {
        json!({"dataChannels":[{"errorCode":"not_available","id":4,"dataChannelName":CHANNEL}]})
    } else {
        json!({"dataChannels":[{"id":4,"location":"remote","dataChannelName":CHANNEL}]})
    };
    exchange(server, "POST /sink1/datachannels/new",
        Some(json!({"dataChannels":[{"location":"remote","dataChannelName":CHANNEL,"sessionId":"player1","canReply":true,"ordered":false,"maxRetransmits":0}]})),
        response).await
}

async fn release(server: &TcpListener, reject: bool) -> Result<()> {
    if !reject {
        exchange(
            server,
            "PUT /sink1/datachannels/close",
            Some(json!({"dataChannels":[{"id":4}]})),
            json!({"dataChannels":[{"id":4}]}),
        )
        .await?;
    }
    exchange(
        server,
        "PUT /player1/datachannels/close",
        Some(json!({"dataChannels":[{"id":3}]})),
        json!({"dataChannels":[{"id":3}]}),
    )
    .await
}

async fn mock_api() -> Result<(TcpListener, Api)> {
    let server = TcpListener::bind("127.0.0.1:0").await?;
    let mut api = Api::new("test-app", "test-only")?;
    api.base = format!("http://{}", server.local_addr()?);
    Ok((server, api))
}

async fn run(reject: bool) -> Result<()> {
    let (server, api) = mock_api().await?;
    let script = async {
        for id in ["player1", "sink1"] {
            assert_eq!(setup(&server, id, "offer").await?, "answer");
        }
        allocate(&server, reject).await?;
        release(&server, reject).await
    };
    let client = async {
        let (mut tx, reserved, sdp) = api.start().await?;
        assert_eq!((reserved, sdp), (0, "offer".into()));
        tx.answer("answer".into()).await?;
        let (mut rx, _, _) = api.start().await?;
        rx.answer("answer".into()).await?;
        assert_eq!(tx.allocate(None).await?, 3);
        let result = rx.allocate(Some(&tx)).await;
        if reject {
            assert!(result.is_err());
        } else {
            assert_eq!(result?, 4);
        }
        rx.close().await?;
        tx.close().await?;
        Ok::<_, anyhow::Error>(())
    };
    tokio::try_join!(client, script)?;
    Ok(())
}

async fn endpoint(server: &TcpListener, id: &str) -> Result<Peer> {
    let mut peer = Peer::new(true, 0).await?;
    let offer = peer.offer().await?;
    peer.accept(setup(server, id, &offer).await?).await?;
    peer.connected().await?;
    Ok(peer)
}

// API の HTTP サーバーと SFU は同一ホストに置く。クライアントと中継だけは
// 実環境の構成でホストの IPv4 候補を集めるので、通常の CI では実行しない。
#[tokio::test]
#[ignore = "ローカルの IPv4 インターフェースを使う。外部の SFU と認証情報は不要"]
async fn negotiates_real_sdp_through_mock_api_and_routes_both_ways() -> Result<()> {
    let (server, api) = mock_api().await?;
    let sfu = async {
        let tx = endpoint(&server, "player1").await?;
        let rx = endpoint(&server, "sink1").await?;
        allocate(&server, false).await?;
        let (mut tx, mut rx) = tokio::try_join!(tx.channel(3), rx.channel(4))?;
        let mut input_seen = false;
        let mut state_seen = false;
        loop {
            tokio::select! {
                bytes = tx.recv() => {
                    let bytes = bytes?;
                    let message = ServerMessage::decode(&bytes)?;
                    rx.send(&bytes).await?;
                    match message {
                        ServerMessage::Snapshot(_) => state_seen = true,
                        ServerMessage::Pong { .. } => break,
                        _ => anyhow::bail!("制御メッセージが下りに混入しました"),
                    }
                }
                bytes = rx.recv() => {
                    let bytes = bytes?;
                    match ClientMessage::decode(&bytes)? {
                        ClientMessage::Input(_) => input_seen = true,
                        ClientMessage::Ping { .. } => {}
                        _ => anyhow::bail!("制御メッセージが上りに混入しました"),
                    }
                    tx.send(&bytes).await?;
                }
            }
        }
        assert!(input_seen && state_seen);
        release(&server, false).await
    };
    let client = crate::tests::exercise(Duration::ZERO, Some(&api), false);
    timeout(Duration::from_secs(15), async {
        tokio::try_join!(client, sfu)
    })
    .await??;
    Ok(())
}

#[tokio::test]
async fn follows_sfu_contract_and_releases_partial_allocations() -> Result<()> {
    for reject in [false, true] {
        timeout(Duration::from_secs(4), run(reject)).await??;
    }
    Ok(())
}

#[test]
fn credentials_and_identifier_are_checked_before_connecting() {
    assert!(Api::new("invalid/app", "test-only").is_err());
    assert!(Api::new("test-app", "").is_err());
    assert!(!identifier("../new"));
}
