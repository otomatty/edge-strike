use super::*;
use edge_realtime::Link;
use edge_shared::{
    constants::PROTOCOL_VERSION,
    movement::MoveInput,
    protocol::{ClientMessage, InputFrame, PlayerId, ServerMessage, Snapshot},
};

#[test]
fn routes_only_native_clients_to_fixed_upstream() {
    for path in ["/room/a/ws", "/room/a_2-3/ws?tick_hz=60&map=basin"] {
        let request = Request::builder().uri(path).body(()).unwrap();
        assert_eq!(route(&request), Some(path));
        let browser = Request::builder()
            .uri(path)
            .header("origin", "https://example.com")
            .body(())
            .unwrap();
        assert!(route(&browser).is_none());
    }
    for path in [
        "/room/a/info",
        "/room//ws",
        "/room/a/b/ws",
        "/room/a%2fb/ws",
        "ws://example.com/room/a/ws",
    ] {
        let request = Request::builder().uri(path).body(()).unwrap();
        assert!(route(&request).is_none());
    }
    for base in [
        "https://example.com",
        "ws://example.com",
        "wss://example.com/path",
        "wss://example.com?x=1",
        "wss://x@example.com",
    ] {
        assert!(upstream(base).is_err(), "{base}");
    }
    assert_eq!(
        upstream("ws://127.0.0.1:8787/").unwrap(),
        "ws://127.0.0.1:8787"
    );
    assert!(upstream("wss://example.com").is_ok());
}

fn encode(client: ClientMessage) -> Vec<u8> {
    let mut data = Vec::new();
    client.encode(&mut data);
    data
}

fn server(message: ServerMessage) -> Message {
    let mut data = Vec::new();
    message.encode(&mut data);
    Message::binary(data)
}

fn input(seq: u32) -> Vec<u8> {
    encode(ClientMessage::Input(InputFrame {
        seq,
        client_time_us: 0,
        input: MoveInput::default(),
        fire: false,
    }))
}

fn snapshot(tick: u32) -> Message {
    server(ServerMessage::Snapshot(Snapshot {
        tick,
        server_time_ms: 1,
        ack_input_seq: 2,
        ack_client_time_us: 0,
        hits: 0,
        players: Vec::new(),
    }))
}

pub(super) async fn exercise(
    wait_for_players: Duration,
    api: Option<&Api>,
    repeat_state: bool,
) -> Result<()> {
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("ws://{}", upstream.local_addr()?);
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("ws://{}/room/test/ws?tick_hz=60", listener.local_addr()?);
    let relay = async {
        let mut sessions = Sessions::default();
        let result = run(
            listener.accept().await?.0,
            api,
            &base,
            &mut sessions,
            repeat_state,
        )
        .await;
        sessions.close().await;
        result
    };
    let hello = encode(ClientMessage::Hello {
        protocol_version: PROTOCOL_VERSION,
    });
    let ping = encode(ClientMessage::Ping {
        seq: 1,
        client_time_us: 40,
    });
    let test = async {
        let mut client = Link::connect(&url).await?;
        assert!(client.send(&ping).await.is_err());
        assert!(
            client
                .send(&encode(ClientMessage::Hello {
                    protocol_version: PROTOCOL_VERSION.wrapping_add(1)
                }))
                .await
                .is_err()
        );
        client.send(&hello).await?;
        assert!(client.send(&hello).await.is_err());
        assert!(Mode::Benchmark.valid_welcome(&client.recv().await?));
        tokio::time::sleep(wait_for_players).await;
        let first = if repeat_state { 1 } else { 4 };
        for tick in first..=5 {
            assert!(
                matches!(ServerMessage::decode(&client.recv().await?)?, ServerMessage::Snapshot(s) if s.tick == tick)
            );
        }
        client.send(&input(2)).await?;
        client.send(&input(2)).await?;
        client.send(&input(1)).await?;
        client.send(&ping).await?;
        assert!(matches!(
            ServerMessage::decode(&client.recv().await?)?,
            ServerMessage::Pong { seq: 1, .. }
        ));
        if !repeat_state {
            // この経路では試合側から重複と旧状態を明示的に送る。
            // 中継が混雑時に破棄できる追加分には、実時間での到着を要求しない。
            assert!(client.discarded_state_bytes() >= snapshot(4).len() as u64);
        }
        client.close().await;
        // Link を保持しても WebRTC の転送が再開しない。二重に終了しても安全。
        assert!(client.send(&ping).await.is_err());
        assert!(client.recv().await.is_err());
        client.close().await;
        Ok::<_, anyhow::Error>(())
    };
    let room = async {
        let mut ws = tokio_tungstenite::accept_async(upstream.accept().await?.0).await?;
        assert_eq!(
            signaling::next(&mut ws).await?,
            Message::binary(hello.clone())
        );
        ws.send(server(ServerMessage::Welcome {
            protocol_version: PROTOCOL_VERSION,
            player_id: PlayerId(0),
            tick_hz: 60,
            max_players: 2,
        }))
        .await?;
        if repeat_state {
            for tick in 1..=5 {
                ws.send(snapshot(tick)).await?;
                tokio::time::sleep(Duration::from_millis(33)).await;
            }
        } else {
            for tick in [4, 4, 3, 5] {
                ws.send(snapshot(tick)).await?;
            }
        }
        assert_eq!(signaling::next(&mut ws).await?, Message::binary(input(2)));
        assert_eq!(
            signaling::next(&mut ws).await?,
            Message::binary(ping.clone())
        );
        ws.send(server(ServerMessage::Pong {
            seq: 1,
            client_time_us: 40,
            server_time_ms: 5,
        }))
        .await?;
        assert!(matches!(ws.next().await, Some(Ok(Message::Close(_)))));
        Ok::<_, anyhow::Error>(())
    };
    tokio::try_join!(relay, test, room)?;
    Ok(())
}

#[tokio::test]
async fn two_webrtc_legs_share_one_match_socket_and_filter_stale_frames() -> Result<()> {
    timeout(
        Duration::from_secs(12),
        exercise(Duration::ZERO, None, false),
    )
    .await?
}

#[tokio::test]
async fn early_player_can_wait_for_others_before_first_input() -> Result<()> {
    let wait = IO_TIMEOUT + Duration::from_millis(250);
    timeout(Duration::from_secs(12) + wait, exercise(wait, None, false)).await?
}

#[tokio::test]
async fn enabling_repeats_keeps_one_update_per_tick() -> Result<()> {
    timeout(
        Duration::from_secs(12),
        exercise(Duration::ZERO, None, true),
    )
    .await?
}
