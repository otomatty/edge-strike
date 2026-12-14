use std::{
    collections::VecDeque,
    fmt::Write as _,
    future::pending,
    ops::AddAssign,
    sync::Arc,
    time::{Duration, Instant},
};

use edge_shared::{
    constants::PROTOCOL_VERSION,
    movement::MoveInput,
    protocol::{ClientMessage, InputFrame, PlayerId, ServerMessage},
};
use futures_util::{SinkExt, StreamExt};
use tokio::{
    net::TcpStream,
    sync::{mpsc, watch},
    time::{self, Interval, MissedTickBehavior},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async_with_config, tungstenite::Message,
};

use crate::{
    Args, Timer,
    record::{Kind, Record, RecordBatch},
};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(1);
type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Clone, Copy)]
pub(crate) struct Window {
    pub start: Instant,
    pub deadline: Instant,
}

#[derive(Default)]
pub(crate) struct Traffic {
    pub hello: u64,
    pub inputs: u64,
    pub pings: u64,
    pub pongs_on_time: u64,
    pub ping_timeouts: u64,
    pub pongs_late: u64,
    pub received: u64,
    pub sent_bytes: u64,
    pub received_bytes: u64,
    pub interrupted: u32,
}

impl AddAssign for Traffic {
    fn add_assign(&mut self, other: Self) {
        self.hello += other.hello;
        self.inputs += other.inputs;
        self.pings += other.pings;
        self.pongs_on_time += other.pongs_on_time;
        self.ping_timeouts += other.ping_timeouts;
        self.pongs_late += other.pongs_late;
        self.received += other.received;
        self.sent_bytes += other.sent_bytes;
        self.received_bytes += other.received_bytes;
        self.interrupted += other.interrupted;
    }
}

pub(crate) fn connection_url(args: &Args) -> String {
    let timer = match args.timer {
        Timer::Interval => "interval",
        Timer::Timeout => "timeout",
    };
    let mut url = format!(
        "{}/room/{}/ws?tick_hz={}&timer={timer}&rays={}&rewind={}",
        args.url.trim_end_matches('/'),
        url_component(&args.room),
        args.tick_hz,
        args.rays,
        args.rewind,
    );
    if let Some(hint) = &args.hint {
        url.push_str("&hint=");
        url.push_str(&url_component(hint));
    }
    url
}

fn url_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            write!(encoded, "%{byte:02X}").expect("文字列への書き込みは失敗しません");
        }
    }
    encoded
}

pub(crate) async fn run(
    bot: u32,
    epoch: Instant,
    args: Arc<Args>,
    url: Arc<str>,
    records: mpsc::UnboundedSender<RecordBatch>,
    ready: mpsc::Sender<()>,
    mut start: watch::Receiver<Option<Window>>,
) -> Traffic {
    let mut session = Session {
        bot,
        epoch,
        player_id: None,
        records,
        traffic: Traffic::default(),
        pending_pings: VecDeque::new(),
    };
    time::sleep(Duration::from_millis(50 * u64::from(bot))).await;
    let socket = session.prepare(&url).await;
    drop(ready);

    let mut socket = match socket {
        Ok(socket) => socket,
        Err(end) => {
            session.record(Instant::now(), end);
            return session.traffic;
        }
    };

    let (ended_at, outcome) = match session.wait_for_start(&mut socket, &mut start).await {
        Ok((window, buffered)) => {
            let mut last_snapshot = None;
            let result = time::timeout_at(
                window.deadline.into(),
                session.measure(&mut socket, &args, window, buffered, &mut last_snapshot),
            )
            .await;
            let now = Instant::now();
            let (ended_at, outcome) = match result {
                Ok(Err(end)) if now < window.deadline => (now, Err(end)),
                _ => (window.deadline, Ok(())),
            };
            while let Some((seq, _)) = session.pending_pings.pop_front() {
                session.record_ping_timeout(ended_at, seq, args.ping_timeout_ms);
            }
            let (tick, since) =
                last_snapshot.map_or((None, window.start), |(tick, at)| (Some(tick), at));
            session.record(
                ended_at,
                Kind::GapAtEnd {
                    tick,
                    interval: ended_at.duration_since(since),
                },
            );
            (ended_at, outcome)
        }
        Err(end) => (Instant::now(), Err(end)),
    };
    let end = match outcome {
        Ok(()) => Kind::Closed("計測終了".into()),
        Err(end) => {
            session.traffic.interrupted = 1;
            end
        }
    };
    session.record(ended_at, end);
    close(&mut socket).await;
    session.traffic
}

struct Session {
    bot: u32,
    epoch: Instant,
    player_id: Option<PlayerId>,
    records: mpsc::UnboundedSender<RecordBatch>,
    traffic: Traffic,
    pending_pings: VecDeque<(u32, Instant)>,
}

impl Session {
    async fn prepare(&mut self, url: &str) -> Result<Socket, Kind> {
        let begin = Instant::now();
        // ping や入力の小さな送信が TCP の ACK 待ちで遅れないようにする。
        let (mut socket, _) = time::timeout(
            HANDSHAKE_TIMEOUT,
            connect_async_with_config(url, None, true),
        )
        .await
        .map_err(|_| error("接続がタイムアウトしました"))?
        .map_err(|err| error(format!("接続に失敗しました ({err})")))?;

        let welcome = time::timeout(HANDSHAKE_TIMEOUT, async {
            self.send(
                &mut socket,
                ClientMessage::Hello {
                    protocol_version: PROTOCOL_VERSION,
                },
            )
            .await?;
            loop {
                if let Some(frame) = self.receive(&mut socket).await? {
                    return match frame.message {
                        ServerMessage::Welcome {
                            protocol_version: PROTOCOL_VERSION,
                            player_id,
                            tick_hz,
                            ..
                        } => Ok((frame.at, player_id, tick_hz)),
                        ServerMessage::Welcome {
                            protocol_version, ..
                        } => Err(error(format!(
                            "プロトコルのバージョンが異なります ({protocol_version})"
                        ))),
                        _ => Err(error("最初のメッセージが Welcome ではありません")),
                    };
                }
            }
        })
        .await
        .unwrap_or_else(|_| Err(error("Welcome の待機がタイムアウトしました")));
        let (at, player_id, tick_hz) = match welcome {
            Ok(welcome) => welcome,
            Err(end) => {
                close(&mut socket).await;
                return Err(end);
            }
        };
        self.player_id = Some(player_id);
        self.record(
            at,
            Kind::Connected {
                tick_hz,
                rtt: at.duration_since(begin),
            },
        );
        Ok(socket)
    }

    async fn wait_for_start(
        &mut self,
        socket: &mut Socket,
        start: &mut watch::Receiver<Option<Window>>,
    ) -> Result<(Window, Option<Received>), Kind> {
        let mut buffered: Option<Received> = None;
        loop {
            if let Some(window) = *start.borrow_and_update() {
                return Ok((window, buffered.filter(|frame| frame.at >= window.start)));
            }

            // 通知と受信が重なる場合に備え、開始時刻を再確認するまで最後の 1 件を残す。
            tokio::select! {
                biased;
                result = start.changed() => result.map_err(|_| error("計測開始が取り消されました"))?,
                frame = self.receive(socket) => {
                    if let Some(snapshot @ Received { message: ServerMessage::Snapshot(_), .. }) = frame? {
                        buffered = Some(snapshot);
                    }
                }
            }
        }
    }

    async fn measure(
        &mut self,
        socket: &mut Socket,
        args: &Args,
        window: Window,
        mut buffered: Option<Received>,
        last_snapshot: &mut Option<(u32, Instant)>,
    ) -> Result<(), Kind> {
        let mut input_tick = ticker(window.start, args.input_hz);
        let ping_timeout = Duration::from_millis(args.ping_timeout_ms);
        let mut ping_tick = (args.ping_hz != 0 && window.deadline - window.start > ping_timeout)
            .then(|| ticker(window.start, args.ping_hz));
        let mut input = InputGenerator::new(args.seed.wrapping_add(u64::from(self.bot)));
        let mut ping_seq = 0_u32;
        let mut last_ack = 0;
        loop {
            let now = Instant::now();
            if now >= window.deadline {
                break;
            }
            self.expire_pings(now, args.ping_timeout_ms);
            tokio::select! {
                _ = input_tick.tick() => {
                    // 入力と計測終了のタイマーが同時に起きた場合も、終了時刻以降は送らない。
                    let sent_at = Instant::now();
                    if sent_at >= window.deadline {
                        break;
                    }
                    let message = input.next(
                        sent_at.duration_since(self.epoch).as_micros() as u64,
                        args.fire_every,
                    );
                    self.send(socket, message).await?;
                }
                _ = ping_timer(&mut ping_tick) => {
                    let sent_at = Instant::now();
                    if window.deadline.saturating_duration_since(sent_at) <= ping_timeout {
                        ping_tick = None;
                        continue;
                    }
                    ping_seq = ping_seq.wrapping_add(1);
                    let message = ClientMessage::Ping {
                        seq: ping_seq,
                        client_time_us: sent_at.duration_since(self.epoch).as_micros() as u64,
                    };
                    self.send(socket, message).await?;
                    self.pending_pings.push_back((ping_seq, sent_at));
                }
                result = async {
                    if let Some(frame) = buffered.take() {
                        return Ok(Some(frame));
                    }
                    self.receive(socket).await
                } => {
                    let Some(frame) = result? else { continue };
                    if frame.at >= window.deadline {
                        break;
                    }
                    let elapsed = frame.at.duration_since(self.epoch);
                    let mut initial_gap = None;
                    let kind = match frame.message {
                        ServerMessage::Snapshot(snapshot) => {
                            let previous = last_snapshot.replace((snapshot.tick, frame.at));
                            let (gap, interval) = if let Some((tick, at)) = previous {
                                (Some(snapshot.tick.wrapping_sub(tick)), Some(frame.at.duration_since(at)))
                            } else {
                                initial_gap = Some(Kind::GapAtStart {
                                    tick: snapshot.tick,
                                    interval: frame.at.duration_since(window.start),
                                });
                                (None, None)
                            };
                            let seq = snapshot.ack_input_seq;
                            let ack_delay = if seq > last_ack {
                                elapsed.checked_sub(Duration::from_micros(snapshot.ack_client_time_us))
                            } else {
                                None
                            };
                            last_ack = seq;
                            Kind::Snapshot {
                                tick: snapshot.tick,
                                gap,
                                interval,
                                ack_delay,
                                bytes: frame.bytes,
                                players: snapshot.players.len(),
                                hits: snapshot.hits,
                                seq,
                                server_time_ms: snapshot.server_time_ms,
                            }
                        }
                        ServerMessage::Pong { seq, client_time_us, server_time_ms } => {
                            self.expire_pings(frame.at, args.ping_timeout_ms);
                            let late = if let Some(index) = self.pending_pings.iter().position(|&(pending, _)| pending == seq) {
                                self.pending_pings.remove(index);
                                self.traffic.pongs_on_time += 1;
                                false
                            } else {
                                self.traffic.pongs_late += 1;
                                true
                            };
                            Kind::Pong {
                                rtt: elapsed.checked_sub(Duration::from_micros(client_time_us)),
                                seq,
                                bytes: frame.bytes,
                                server_time_ms,
                                late,
                            }
                        }
                        ServerMessage::Welcome { .. } => return Err(error("Welcome が再度届きました")),
                    };
                    self.record_with_preceding(frame.at, kind, initial_gap);
                }
            }
        }
        Ok(())
    }

    fn expire_pings(&mut self, now: Instant, timeout_ms: u64) {
        let timeout = Duration::from_millis(timeout_ms);
        while let Some(&(seq, sent_at)) = self.pending_pings.front() {
            if now.duration_since(sent_at) < timeout {
                break;
            }
            self.pending_pings.pop_front();
            self.record_ping_timeout(now, seq, timeout_ms);
        }
    }

    fn record_ping_timeout(&mut self, at: Instant, seq: u32, timeout_ms: u64) {
        self.traffic.ping_timeouts += 1;
        self.record(at, Kind::PingTimeout { seq, timeout_ms });
    }

    async fn send(&mut self, socket: &mut Socket, message: ClientMessage) -> Result<(), Kind> {
        let mut bytes = Vec::new();
        message.encode(&mut bytes);
        let len = bytes.len() as u64;
        socket
            .send(Message::Binary(bytes.into()))
            .await
            .map_err(|err| error(format!("送信に失敗しました ({err})")))?;
        self.traffic.sent_bytes += len;
        match message {
            ClientMessage::Hello { .. } => self.traffic.hello += 1,
            ClientMessage::Input(_) => self.traffic.inputs += 1,
            ClientMessage::Ping { .. } => self.traffic.pings += 1,
        }
        Ok(())
    }

    async fn receive(&mut self, socket: &mut Socket) -> Result<Option<Received>, Kind> {
        let message = socket.next().await;
        let at = Instant::now();
        match message {
            Some(Ok(Message::Binary(bytes))) => {
                self.traffic.received += 1;
                self.traffic.received_bytes += bytes.len() as u64;
                let message = ServerMessage::decode(&bytes)
                    .map_err(|err| error(format!("デコードに失敗しました ({err})")))?;
                Ok(Some(Received {
                    at,
                    message,
                    bytes: bytes.len(),
                }))
            }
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

    fn record(&self, at: Instant, kind: Kind) {
        self.record_with_preceding(at, kind, None);
    }

    fn record_with_preceding(&self, at: Instant, kind: Kind, preceding: Option<Kind>) {
        let record = |kind| Record {
            t: at.duration_since(self.epoch),
            bot: self.bot,
            player_id: self.player_id,
            kind,
        };
        let _ = self.records.send(RecordBatch {
            record: record(kind),
            preceding: preceding.map(|kind| Box::new(record(kind))),
        });
    }
}

struct Received {
    at: Instant,
    message: ServerMessage,
    bytes: usize,
}

async fn close(socket: &mut Socket) {
    let _ = time::timeout(CLOSE_TIMEOUT, async {
        SinkExt::close(socket).await?;
        while let Some(Ok(message)) = socket.next().await {
            if message.is_close() {
                break;
            }
        }
        Ok::<(), tokio_tungstenite::tungstenite::Error>(())
    })
    .await;
}

fn error(detail: impl Into<String>) -> Kind {
    Kind::Error(detail.into())
}

fn ticker(start: Instant, hz: u32) -> Interval {
    let mut timer = time::interval_at(start.into(), Duration::from_secs_f64(1.0 / f64::from(hz)));
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    timer
}

async fn ping_timer(timer: &mut Option<Interval>) {
    match timer {
        Some(timer) => {
            timer.tick().await;
        }
        None => pending().await,
    }
}

struct InputGenerator {
    state: u64,
    seq: u32,
    yaw: f32,
}

impl InputGenerator {
    fn new(seed: u64) -> Self {
        Self {
            state: seed,
            seq: 0,
            yaw: 0.0,
        }
    }

    fn next(&mut self, client_time_us: u64, fire_every: u32) -> ClientMessage {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let sample = (self.state >> 40) as f32 / (1 << 24) as f32;
        self.yaw = (self.yaw + (sample - 0.5) * 0.04) % std::f32::consts::TAU;
        self.seq = self.seq.wrapping_add(1).max(1);
        ClientMessage::Input(InputFrame {
            seq: self.seq,
            client_time_us,
            input: MoveInput {
                forward: 1.0,
                yaw: self.yaw,
                ..MoveInput::default()
            },
            fire: fire_every != 0 && self.seq.is_multiple_of(fire_every),
        })
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use edge_shared::{constants::MAX_PLAYERS, protocol::Snapshot};
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;

    use super::*;

    #[test]
    fn connection_url_handles_trailing_slashes_and_optional_hint() {
        let args = Args::parse_from(["edge-bot", "--url", "ws://localhost:1234///"]);
        assert_eq!(
            connection_url(&args),
            "ws://localhost:1234/room/bench/ws?tick_hz=30&timer=interval&rays=0&rewind=0"
        );
        let args = Args::parse_from([
            "edge-bot",
            "--url",
            "wss://localhost/",
            "--room",
            "a/b",
            "--tick-hz",
            "60",
            "--timer",
            "timeout",
            "--rays",
            "4096",
            "--rewind",
            "64",
            "--hint",
            "wnam&",
        ]);
        assert_eq!(
            connection_url(&args),
            "wss://localhost/room/a%2Fb/ws?tick_hz=60&timer=timeout&rays=4096&rewind=64&hint=wnam%26"
        );
    }

    #[test]
    fn input_generation_repeats_for_the_same_seed() {
        let mut a = InputGenerator::new(1);
        let mut b = InputGenerator::new(1);
        let mut c = InputGenerator::new(2);
        let mut differs = false;
        for seq in 1..=30 {
            let timestamp = u64::from(seq) * 1000;
            let input = a.next(timestamp, 5);
            assert_eq!(input, b.next(timestamp, 5));
            differs |= input != c.next(timestamp, 5);
            let ClientMessage::Input(frame) = input else {
                panic!("Input を期待しました");
            };
            assert_eq!(frame.seq, seq);
            assert_eq!(frame.client_time_us, timestamp);
            assert_eq!(frame.input.forward, 1.0);
            assert_eq!(frame.fire, seq.is_multiple_of(5));
        }
        assert!(differs);
        let ClientMessage::Input(frame) = a.next(0, 0) else {
            panic!("Input を期待しました");
        };
        assert!(!frame.fire);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn session_records_welcome_snapshots_and_pong() {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("ローカルで待ち受けできる");
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut socket = accept_async(stream).await.unwrap();
            let welcome = ServerMessage::Welcome {
                protocol_version: PROTOCOL_VERSION,
                player_id: PlayerId(7),
                tick_hz: 30,
                max_players: MAX_PLAYERS as u8,
            };
            let mut bytes = Vec::new();
            welcome.encode(&mut bytes);
            socket.send(Message::Binary(bytes.into())).await.unwrap();

            let mut welcomed = false;
            let mut tick = 0;
            while let Some(message) = socket.next().await {
                let payload = match message.unwrap() {
                    Message::Binary(payload) => payload,
                    Message::Close(_) => {
                        socket.flush().await.unwrap();
                        break;
                    }
                    other => panic!("バイナリメッセージを期待しました ({other:?})"),
                };
                let reply = match ClientMessage::decode(&payload).unwrap() {
                    ClientMessage::Hello { protocol_version } => {
                        assert_eq!(protocol_version, PROTOCOL_VERSION);
                        welcomed = true;
                        continue;
                    }
                    ClientMessage::Input(frame) => {
                        assert!(welcomed);
                        tick += 1;
                        ServerMessage::Snapshot(Snapshot {
                            tick,
                            server_time_ms: 100,
                            ack_input_seq: frame.seq,
                            ack_client_time_us: frame.client_time_us,
                            hits: 0,
                            players: Vec::new(),
                        })
                    }
                    ClientMessage::Ping {
                        seq,
                        client_time_us,
                    } => {
                        assert!(welcomed);
                        ServerMessage::Pong {
                            seq,
                            client_time_us,
                            server_time_ms: 100,
                        }
                    }
                };
                let mut bytes = Vec::new();
                reply.encode(&mut bytes);
                socket.send(Message::Binary(bytes.into())).await.unwrap();
            }
        });

        let args = Arc::new(Args::parse_from([
            "edge-bot",
            "--players",
            "1",
            "--ping-timeout-ms",
            "250",
        ]));
        let (records_tx, mut records_rx) = mpsc::unbounded_channel();
        let (ready_tx, mut ready_rx) = mpsc::channel(1);
        let (start_tx, start_rx) = watch::channel(None);
        let task = tokio::spawn(run(
            0,
            Instant::now(),
            args,
            format!("ws://{addr}").into(),
            records_tx,
            ready_tx,
            start_rx,
        ));

        assert!(
            time::timeout(Duration::from_secs(3), ready_rx.recv())
                .await
                .unwrap()
                .is_none()
        );
        let start = Instant::now();
        start_tx.send_replace(Some(Window {
            start,
            deadline: start + Duration::from_millis(500),
        }));
        let traffic = time::timeout(Duration::from_secs(3), task)
            .await
            .unwrap()
            .unwrap();
        time::timeout(Duration::from_secs(3), server)
            .await
            .unwrap()
            .unwrap();

        let mut connected = 0;
        let mut snapshots = 0;
        let mut pongs = 0;
        for record in
            std::iter::from_fn(|| records_rx.try_recv().ok()).flat_map(RecordBatch::into_records)
        {
            assert_eq!(record.player_id, Some(PlayerId(7)));
            match record.kind {
                Kind::Connected { tick_hz: 30, .. } => connected += 1,
                Kind::Snapshot {
                    gap,
                    interval,
                    ack_delay: Some(_),
                    ..
                } => {
                    assert_eq!(gap, (snapshots != 0).then_some(1));
                    assert_eq!(interval.is_some(), snapshots != 0);
                    snapshots += 1;
                }
                Kind::Pong { rtt: Some(_), .. } => pongs += 1,
                Kind::GapAtStart { tick: 1, .. } => assert_eq!(snapshots, 0),
                Kind::GapAtEnd {
                    tick: Some(tick), ..
                } => assert_eq!(u64::from(tick), snapshots),
                Kind::Closed(_) => {}
                Kind::PingTimeout { .. } => {}
                _ => panic!("予期しない計測記録です"),
            }
        }
        assert_eq!(connected, 1);
        assert!(snapshots >= 2);
        assert!(pongs >= 1);
        assert_eq!(traffic.interrupted, 0);
        assert_eq!(traffic.hello, 1);
        assert_eq!(traffic.received, 1 + snapshots + pongs);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn session_counts_missing_and_late_pongs_and_stops_sending_before_deadline() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            stream.set_nodelay(true).unwrap();
            let mut socket = accept_async(stream).await.unwrap();
            let mut bytes = Vec::new();
            ServerMessage::Welcome {
                protocol_version: PROTOCOL_VERSION,
                player_id: PlayerId(7),
                tick_hz: 30,
                max_players: MAX_PLAYERS as u8,
            }
            .encode(&mut bytes);
            socket.send(Message::Binary(bytes.into())).await.unwrap();

            let mut pings = Vec::new();
            let mut inputs = Vec::new();
            while let Some(message) = socket.next().await {
                let payload = match message.unwrap() {
                    Message::Binary(payload) => payload,
                    Message::Close(_) => {
                        socket.flush().await.unwrap();
                        break;
                    }
                    other => panic!("バイナリメッセージを期待しました ({other:?})"),
                };
                let (seq, client_time_us) = match ClientMessage::decode(&payload).unwrap() {
                    ClientMessage::Input(frame) => {
                        inputs.push(frame.client_time_us);
                        continue;
                    }
                    ClientMessage::Ping {
                        seq,
                        client_time_us,
                    } => (seq, client_time_us),
                    ClientMessage::Hello { .. } => continue,
                };
                pings.push(client_time_us);
                if seq == 2 {
                    time::sleep(Duration::from_millis(180)).await;
                } else if seq == 3 {
                    continue;
                }
                let mut bytes = Vec::new();
                ServerMessage::Pong {
                    seq,
                    client_time_us,
                    server_time_ms: 0,
                }
                .encode(&mut bytes);
                socket.send(Message::Binary(bytes.into())).await.unwrap();
            }
            (pings, inputs)
        });

        let args = Arc::new(Args::parse_from([
            "edge-bot",
            "--ping-hz",
            "20",
            "--ping-timeout-ms",
            "100",
        ]));
        let timeout = Duration::from_millis(args.ping_timeout_ms);
        let (records_tx, mut records_rx) = mpsc::unbounded_channel();
        let (ready_tx, mut ready_rx) = mpsc::channel(1);
        let (start_tx, start_rx) = watch::channel(None);
        let epoch = Instant::now();
        let task = tokio::spawn(run(
            0,
            epoch,
            args,
            format!("ws://{addr}").into(),
            records_tx,
            ready_tx,
            start_rx,
        ));
        let (traffic, (pings, inputs), deadline) = time::timeout(Duration::from_secs(3), async {
            ready_rx.recv().await;
            let start = Instant::now();
            let deadline = start + Duration::from_millis(800);
            start_tx.send_replace(Some(Window { start, deadline }));
            (task.await.unwrap(), server.await.unwrap(), deadline)
        })
        .await
        .expect("3 秒以内に計測を完了する");

        assert_eq!(traffic.interrupted, 0);
        assert!(!inputs.is_empty());
        assert_eq!(traffic.inputs, inputs.len() as u64);
        assert!(
            inputs
                .into_iter()
                .all(|time| epoch + Duration::from_micros(time) < deadline),
            "計測終了時刻以降の入力が送られました"
        );
        assert_eq!(traffic.pings, pings.len() as u64);
        assert_eq!(traffic.pings, traffic.pongs_on_time + traffic.ping_timeouts);
        assert!(traffic.pongs_on_time > 0, "期限内の応答が必要です");
        assert!(traffic.pongs_late > 0, "期限後の応答が必要です");
        assert!(
            pings
                .into_iter()
                .all(|time| epoch + Duration::from_micros(time) < deadline - timeout),
            "締め切りまでに応答期限を確保できない Ping が送られました"
        );

        let records: Vec<_> = std::iter::from_fn(|| records_rx.try_recv().ok())
            .flat_map(RecordBatch::into_records)
            .collect();
        let expired: Vec<_> = records
            .iter()
            .filter_map(|record| match record.kind {
                Kind::PingTimeout {
                    seq,
                    timeout_ms: 100,
                } => Some(seq),
                _ => None,
            })
            .collect();
        assert_eq!(expired.len() as u64, traffic.ping_timeouts);
        assert!(
            expired.contains(&2),
            "期限後に応答した Ping も未応答に数える"
        );
        assert!(expired.contains(&3), "応答がない Ping を未応答に数える");
        assert!(records.iter().any(|record| matches!(
            record.kind,
            Kind::Pong {
                seq: 2,
                late: true,
                rtt: Some(_),
                ..
            }
        )));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn session_records_silence_at_start_and_through_deadline() {
        verify_start_boundary(false).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn snapshot_received_after_start_but_before_notification_is_counted_once() {
        verify_start_boundary(true).await;
    }

    async fn verify_start_boundary(delayed_notification: bool) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (preparation_tx, preparation_rx) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            stream.set_nodelay(true).unwrap();
            let mut socket = accept_async(stream).await.unwrap();
            let mut bytes = Vec::new();
            ServerMessage::Welcome {
                protocol_version: PROTOCOL_VERSION,
                player_id: PlayerId(7),
                tick_hz: 30,
                max_players: MAX_PLAYERS as u8,
            }
            .encode(&mut bytes);
            socket.send(Message::Binary(bytes.into())).await.unwrap();

            let mut bytes = Vec::new();
            ServerMessage::Snapshot(Snapshot {
                tick: 0,
                server_time_ms: 0,
                ack_input_seq: 0,
                ack_client_time_us: 0,
                hits: 0,
                players: Vec::new(),
            })
            .encode(&mut bytes);
            socket.send(Message::Binary(bytes.into())).await.unwrap();
            socket.send(Message::Ping(Vec::new().into())).await.unwrap();
            // 開始通知を送る前に Snapshot が読み取られたことを、後続 Ping への応答で確かめる。
            while let Some(message) = socket.next().await {
                if matches!(message.unwrap(), Message::Pong(_)) {
                    preparation_tx.send(()).unwrap();
                    break;
                }
            }

            let mut tick = 0;
            while let Some(message) = socket.next().await {
                match message.unwrap() {
                    Message::Binary(payload) if tick < 3 => {
                        if let ClientMessage::Input(frame) =
                            ClientMessage::decode(&payload).unwrap()
                        {
                            if tick == 0 {
                                time::sleep(Duration::from_millis(500)).await;
                            }
                            tick += 1;
                            let mut bytes = Vec::new();
                            ServerMessage::Snapshot(Snapshot {
                                tick,
                                server_time_ms: 0,
                                ack_input_seq: frame.seq,
                                ack_client_time_us: frame.client_time_us,
                                hits: 0,
                                players: Vec::new(),
                            })
                            .encode(&mut bytes);
                            socket.send(Message::Binary(bytes.into())).await.unwrap();
                        }
                    }
                    Message::Close(_) => {
                        socket.flush().await.unwrap();
                        break;
                    }
                    _ => {}
                }
            }
        });

        let args = Arc::new(Args::parse_from(["edge-bot", "--ping-hz", "0"]));
        let (records_tx, mut records_rx) = mpsc::unbounded_channel();
        let (ready_tx, mut ready_rx) = mpsc::channel(1);
        let (start_tx, start_rx) = watch::channel(None);
        let epoch = Instant::now();
        let task = tokio::spawn(run(
            0,
            epoch,
            args,
            format!("ws://{addr}").into(),
            records_tx,
            ready_tx,
            start_rx,
        ));
        time::timeout(Duration::from_secs(3), ready_rx.recv())
            .await
            .unwrap();
        time::timeout(Duration::from_secs(3), preparation_rx)
            .await
            .unwrap()
            .unwrap();
        let now = Instant::now();
        let start = if delayed_notification { epoch } else { now };
        let deadline = now + Duration::from_millis(1200);
        start_tx.send_replace(Some(Window { start, deadline }));

        let traffic = time::timeout(Duration::from_secs(3), task)
            .await
            .unwrap()
            .unwrap();
        time::timeout(Duration::from_secs(3), server)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(traffic.interrupted, 0);

        let records: Vec<_> = std::iter::from_fn(|| records_rx.try_recv().ok())
            .flat_map(RecordBatch::into_records)
            .collect();
        let elapsed: Duration = records
            .iter()
            .filter_map(|record| match record.kind {
                Kind::GapAtStart { interval, .. } | Kind::GapAtEnd { interval, .. } => {
                    Some(interval)
                }
                Kind::Snapshot { interval, .. } => interval,
                _ => None,
            })
            .sum();
        assert_eq!(elapsed, deadline.duration_since(start));
        if delayed_notification {
            let [_, start_gap, first, second, _, _, _, _] = &records[..] else {
                panic!("開始通知と重なった Snapshot を含めて 4 件必要です");
            };
            assert!(
                matches!(start_gap.kind, Kind::GapAtStart { tick: 0, interval } if interval == first.t)
            );
            assert!(matches!(
                first.kind,
                Kind::Snapshot {
                    tick: 0,
                    interval: None,
                    ..
                }
            ));
            assert!(matches!(
                second.kind,
                Kind::Snapshot { tick: 1, gap: Some(1), interval: Some(interval), .. }
                    if interval == second.t - first.t
            ));
            return;
        }
        let [_, start_gap, first_snapshot, _, last_snapshot, gap, closed] = &records[..] else {
            panic!("接続、開始時の受信間隔、Snapshot 3 件、終了時の受信間隔、切断の記録が必要です");
        };
        let Kind::GapAtStart { tick: 1, interval } = start_gap.kind else {
            panic!("最初の Snapshot に対応する開始時の受信間隔が必要です");
        };
        assert!(matches!(
            first_snapshot.kind,
            Kind::Snapshot {
                tick: 1,
                gap: None,
                interval: None,
                ..
            }
        ));
        assert_eq!(start_gap.t, first_snapshot.t);
        assert_eq!(interval, start_gap.t - start.duration_since(epoch));
        assert!((Duration::from_millis(450)..=Duration::from_millis(750)).contains(&interval));
        assert!(matches!(last_snapshot.kind, Kind::Snapshot { tick: 3, .. }));
        assert!(matches!(closed.kind, Kind::Closed(_)));
        assert_eq!(gap.t, deadline.duration_since(epoch));
        let Kind::GapAtEnd {
            tick: Some(3),
            interval,
        } = gap.kind
        else {
            panic!("最後の Snapshot に対応する終了時の受信間隔が必要です");
        };
        assert_eq!(interval, gap.t - last_snapshot.t);
        assert!(interval >= Duration::from_millis(350));
    }
}
