//! ローカルで使う案 B の中継。試合の進行は既存の MatchRoom に任せる。
mod cloudflare;
mod repeat;
mod sfu;

use std::{
    io::{self, BufRead, IsTerminal},
    net::Ipv4Addr,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use edge_realtime::{Mode, SETUP_TIMEOUT, Sequence, rtc::Pipe, signaling};
use edge_shared::constants::MAX_PLAYERS;
use futures_util::{SinkExt, StreamExt};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::watch,
    task::JoinSet,
    time::{Instant, timeout},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, accept_hdr_async_with_config, connect_async_with_config,
    tungstenite::{
        Message,
        handshake::server::{Request, Response},
        http::Uri,
    },
};

use cloudflare::Api;
use sfu::Sessions;

type Control = WebSocketStream<TcpStream>;
type Match = WebSocketStream<MaybeTlsStream<TcpStream>>;
const IO_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Parser)]
#[command(about = "試合サーバーと DataChannel をつなぐ検証用の中継（ループバック専用）")]
struct Args {
    #[arg(long, default_value_t = 8790)]
    port: u16,
    /// 接続先は固定し、参加者からは部屋の名前と計測条件だけを受け取る
    #[arg(long, default_value = "ws://127.0.0.1:8787", value_parser = upstream)]
    upstream: String,
    /// 実際の SFU を使うときだけ指定する。App Secret は標準入力の1行目
    #[arg(long)]
    cloudflare_app: Option<String>,
    /// 状態だけを約4ms後にも送る。下りの状態データ量が最大2倍になる
    #[arg(long)]
    repeat_state: bool,
}

fn upstream(value: &str) -> Result<String, String> {
    let uri = value
        .parse::<Uri>()
        .map_err(|_| "試合サーバーの URL が不正です")?;
    let local = matches!(uri.host(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if !matches!(
        (uri.scheme_str(), local),
        (Some("wss"), _) | (Some("ws"), true)
    ) || uri.authority().is_none_or(|a| a.as_str().contains('@'))
        || uri.query().is_some()
        || uri.path() != "/"
        || value.contains('#')
    {
        return Err("試合サーバーのルートを wss またはローカルの ws で指定してください".into());
    }
    Ok(value.trim_end_matches('/').to_owned())
}

fn route(req: &Request) -> Option<&str> {
    if req.headers().contains_key("origin") || req.uri().authority().is_some() {
        return None;
    }
    let room = req
        .uri()
        .path()
        .strip_prefix("/room/")?
        .strip_suffix("/ws")?;
    let path = req.uri().path_and_query()?.as_str();
    ((1..=64).contains(&room.len())
        && room
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        && path.len() <= 512)
        .then_some(path)
}

async fn accept(stream: TcpStream) -> Result<(Control, String)> {
    stream.set_nodelay(true)?;
    let mut path = String::new();
    #[allow(
        clippy::result_large_err,
        reason = "tungstenite の Callback が HTTP レスポンスを直接返すため"
    )]
    let check = |req: &Request, res: Response| {
        if let Some(room) = route(req) {
            path.push_str(room);
            Ok(res)
        } else {
            Err(Response::builder()
                .status(400)
                .body(None)
                .expect("固定の HTTP ステータス"))
        }
    };
    let socket = accept_hdr_async_with_config(stream, check, Some(signaling::config())).await?;
    Ok((socket, path))
}

async fn join(control: &mut Control, url: &str) -> Result<(Match, Mode)> {
    let Message::Binary(hello) = signaling::next(control).await? else {
        bail!("最初のメッセージは Hello が必要です")
    };
    let mode = Mode::hello(&hello)?;
    let (mut room, _) = connect_async_with_config(url, Some(signaling::config()), true).await?;
    room.send(Message::Binary(hello)).await?;
    let Message::Binary(welcome) = signaling::next(&mut room).await? else {
        bail!("試合サーバーから Welcome が届きません")
    };
    ensure!(
        mode.valid_welcome(&welcome),
        "試合サーバーの Welcome が不正です"
    );
    control.send(Message::Binary(welcome)).await?;
    Ok((room, mode))
}

async fn play(
    control: &mut Control,
    pipe: &mut Pipe,
    room: &mut Match,
    mode: Mode,
    repeat_state: bool,
) -> Result<()> {
    let mut repeat = repeat::Repeat::default();
    let mut inputs = Sequence::default();
    // 計測ボットは全員の参加を待ってから最初の入力を送る。
    // 他の参加者の交渉・入室中に先着者を切断しない。送信開始後は通常の期限に戻す。
    let idle = tokio::time::sleep(SETUP_TIMEOUT + 2 * IO_TIMEOUT);
    tokio::pin!(idle);
    loop {
        tokio::select! {
            control_event = control.next() => match control_event.transpose()? {
                None | Some(Message::Close(_)) => return Ok(()),
                Some(Message::Ping(_)) => control.flush().await?,
                Some(Message::Pong(_)) => {}
                _ => bail!("試合データは DataChannel 専用です"),
            },
            received = pipe.recv() => {
                let bytes = received?;
                if let Some(seq) = mode.input_seq(&bytes)? && !inputs.advance(seq) {
                    continue;
                }
                idle.as_mut().reset(tokio::time::Instant::now() + IO_TIMEOUT);
                timeout(IO_TIMEOUT, room.send(Message::Binary(bytes))).await??;
            }
            received = signaling::next(room) => {
                let Message::Binary(bytes) = received? else { bail!("試合サーバーから不正なデータ") };
                let tick = mode.state_tick(&bytes)?;
                let sent = pipe.forward_lossy(&bytes).await?;
                // Pong は1回だけ転送し、保留中の試合状態を上書きしない。
                if repeat_state && tick.is_some() {
                    repeat.replace(Instant::now(), bytes, sent);
                }
            }
            _ = repeat.wait(), if repeat_state => {
                if let Some(bytes) = repeat.take(Instant::now()) {
                    pipe.forward_lossy(&bytes).await?;
                }
            }
            _ = &mut idle => bail!("参加者からの入力が途絶えました"),
        }
    }
}

async fn run(
    stream: TcpStream,
    api: Option<&Api>,
    base: &str,
    sessions: &mut Sessions,
    repeat_state: bool,
) -> Result<()> {
    let (mut control, path) = timeout(IO_TIMEOUT, accept(stream)).await??;
    let mut pipe = timeout(SETUP_TIMEOUT, sessions.negotiate(api, &mut control))
        .await
        .context("SFU 接続待ちが期限切れです")??;
    let (mut room, mode) =
        timeout(IO_TIMEOUT, join(&mut control, &format!("{base}{path}"))).await??;
    let result = tokio::select! {
        result = play(&mut control, &mut pipe, &mut room, mode, repeat_state) => result,
        result = sessions.forward_local() => result,
    };
    let _ = timeout(Duration::from_secs(1), async {
        let _ = tokio::join!(room.close(None), control.close(None));
    })
    .await;
    result
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let api = if let Some(app) = args.cloudflare_app {
        ensure!(
            !io::stdin().is_terminal(),
            "秘密情報は端末に入力せず、標準入力から渡してください"
        );
        let mut secret = String::new();
        io::stdin().lock().read_line(&mut secret)?;
        Some(Api::new(&app, secret.trim())?)
    } else {
        None
    };
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, args.port)).await?;
    let mode = if api.is_some() {
        "Cloudflare Realtime SFU"
    } else {
        "ローカル SFU"
    };
    if args.repeat_state {
        eprintln!("状態の追加送信が有効です。下りの状態データ量は最大2倍になります");
    }
    println!("{mode} で待機中 ws://{}", listener.local_addr()?);
    let (stop, _) = watch::channel(false);
    let mut jobs = JoinSet::new();
    let signal = tokio::signal::ctrl_c();
    tokio::pin!(signal);
    loop {
        tokio::select! {
            _ = &mut signal => break,
            Some(status) = jobs.join_next() => status?,
            conn = listener.accept() => {
                let (stream, _) = conn?;
                if jobs.len() >= MAX_PLAYERS * 2 { continue; }
                let mut shutdown = stop.subscribe();
                let api = api.clone();
                let base = args.upstream.clone();
                jobs.spawn(async move {
                    let mut sessions = Sessions::default();
                    tokio::select! {
                        _ = shutdown.changed() => {}
                        result = run(stream, api.as_ref(), &base, &mut sessions, args.repeat_state) => {
                            if let Err(error) = result { eprintln!("接続を終了しました ({error})"); }
                        }
                    }
                    sessions.close().await;
                });
            }
        }
    }
    stop.send_replace(true);
    while let Some(status) = jobs.join_next().await {
        status?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
