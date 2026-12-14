use super::*;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

// 実際の HTTP リクエストをループバックで確認する。資格情報は使い捨てのテスト値。
async fn exchange(
    server: &TcpListener,
    operation: &str,
    expected: Option<Value>,
    response: Value,
) -> Result<()> {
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
    if let Some(value) = expected {
        assert_eq!(serde_json::from_slice::<Value>(&body)?, value);
    } else {
        assert!(body.is_empty());
    }
    let body = response.to_string();
    let reply = format!(
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    socket.get_mut().write_all(reply.as_bytes()).await?;
    Ok(())
}

async fn setup(server: &TcpListener, id: &str) -> Result<()> {
    exchange(server, "POST /new", None, json!({"sessionId":id})).await?;
    exchange(server, &format!("POST /{id}/datachannels/establish"),
        Some(json!({"dataChannel":{"location":"remote","dataChannelName":"server-events"}})),
        json!({"dataChannel":{"id":0,"dataChannelName":"server-events"},"sessionDescription":{"type":"offer","sdp":"offer"}})).await?;
    exchange(
        server,
        &format!("PUT /{id}/renegotiate"),
        Some(json!({"sessionDescription":{"type":"answer","sdp":"answer"}})),
        json!({}),
    )
    .await
}

async fn script(server: &TcpListener, reject: bool) -> Result<()> {
    setup(server, "player1").await?;
    setup(server, "sink1").await?;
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
        response).await?;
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

async fn run(reject: bool) -> Result<()> {
    let server = TcpListener::bind("127.0.0.1:0").await?;
    let mut api = Api::new("test-app", "test-only")?;
    api.base = format!("http://{}", server.local_addr()?);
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
    tokio::try_join!(client, script(&server, reject))?;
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
