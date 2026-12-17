//! 配布キットの同じフォルダーにある試合サーバーと中継を起動する。
use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use edge_realtime::{Link, Mode};
use edge_shared::protocol::{
    ClientMessage, PlayerId, ServerMessage,
    duel::{Command as Input, Phase, SQUAD_VERSION, State, VERSION},
};
use serde::Deserialize;
use std::{env, io, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::{Child, Command},
    time::timeout,
};

const RELAY: &str = "ws://127.0.0.1:8790";

#[derive(Parser)]
#[command(about = "この PC だけで通信対戦を試す。Enter または Ctrl+C で終了")]
struct Args {
    /// 1対1と2対2の WebRTC 接続で対戦の開始まで試して終了する
    #[arg(long)]
    check: bool,
}

#[derive(Deserialize)]
struct Notice {
    event: String,
    socket: String,
    port: u16,
}

fn match_port(line: &str) -> Result<u16> {
    let notice: Notice = serde_json::from_str(line)?;
    ensure!(
        notice.event == "listen" && notice.socket == "http" && notice.port != 0,
        "試合サーバーの起動通知が不正です"
    );
    Ok(notice.port)
}

async fn launch(dir: &Path, name: &str, args: &[&str]) -> Result<(Child, String)> {
    let binary = dir.join(format!("{name}{}", env::consts::EXE_SUFFIX));
    let mut child = Command::new(&binary)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("{} を起動できません", binary.display()))?;
    // ポートが開いているだけでは既存のプロセスと区別できない。自分で起動した子の通知だけを使う。
    let mut line = String::new();
    let stdout = child.stdout.as_mut().context("起動通知を取得できません")?;
    let mut reader = BufReader::new(stdout.take(4096));
    timeout(Duration::from_secs(15), reader.read_line(&mut line))
        .await
        .with_context(|| format!("{name} の起動がタイムアウトしました"))??;
    ensure!(line.ends_with('\n'), "{name} の起動通知がありません");
    Ok((child, line))
}

async fn participant(teams: bool) -> Result<(Link, PlayerId)> {
    let arena = edge_shared::duel::Arena::Basin;
    let (key, mode, protocol_version) = if teams {
        (arena.squad_key(), Mode::Squad, SQUAD_VERSION)
    } else {
        (arena.room_key(), Mode::Duel, VERSION)
    };
    let url = format!("{RELAY}/room/check-{key}/ws?map={key}&tick_hz=60&timer=timeout");
    let mut link = Link::connect_for(&url, mode).await?;
    let mut bytes = Vec::new();
    ClientMessage::Hello { protocol_version }.encode(&mut bytes);
    link.send(&bytes).await?;
    let ServerMessage::Welcome { player_id, .. } = ServerMessage::decode(&link.recv().await?)?
    else {
        bail!("参加を確認できません")
    };
    let mut input = Input::default();
    loop {
        input.sample(Default::default());
        link.send(&input.encode()).await?;
        let state = State::decode(&link.recv().await?)?;
        if state.phase == Phase::Playing
            && state.ack[..state.game.fighters().len()]
                .iter()
                .all(|seq| *seq != 0)
        {
            return Ok((link, player_id));
        }
        ensure!(state.phase != Phase::Abandoned, "対戦が中断されました");
    }
}

async fn check() -> Result<()> {
    for count in [2, 4] {
        let mut peers =
            futures_util::future::try_join_all((0..count).map(|_| participant(count == 4))).await?;
        let mut seats: Vec<_> = peers.iter().map(|(_, id)| id.0).collect();
        seats.sort_unstable();
        ensure!(
            seats.into_iter().eq(0..count),
            "{count}人の参加番号が一致しません"
        );
        futures_util::future::join_all(peers.iter_mut().map(|(link, _)| link.close())).await;
        println!("WebRTC で{count}人の対戦開始を確認しました");
    }
    Ok(())
}

async fn exit_request() -> Result<()> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        if matches!(io::stdin().read_line(&mut String::new()), Ok(n) if n > 0) {
            let _ = tx.send(());
        }
    });
    tokio::select! {
        Ok(()) = rx => Ok(()),
        status = tokio::signal::ctrl_c() => Ok(status?),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let binary = env::current_exe()?;
    let dir = binary
        .parent()
        .context("実行ファイルの場所を確認できません")?;
    let (mut server, line) = launch(
        dir,
        "workerd",
        &["serve", "--control-fd=1", "tools/ci/match.capnp"],
    )
    .await?;
    let port = match_port(&line)?;
    let response = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()?
        .get(format!("http://127.0.0.1:{port}/health"))
        .send()
        .await?;
    ensure!(
        response.status() == 200 && response.text().await? == "ok",
        "試合サーバーの確認に失敗しました"
    );
    let upstream = format!("ws://127.0.0.1:{port}");
    let (mut relay, line) = launch(dir, "edge-relay", &["--upstream", &upstream])
        .await
        .context("ポート8790が使用中でないか確認してください")?;
    ensure!(
        line.trim_end().ends_with(&format!(" {RELAY}")),
        "中継の起動通知が不正です"
    );
    println!(
        "準備完了 {RELAY}\nゲームを2つまたは4つ起動し、同じ部屋名・地区・人数で参加してください。Enter または Ctrl+C で終了します。"
    );
    let result = tokio::select! {
        status = server.wait() => bail!("試合サーバーが停止しました {:?}", status?),
        status = relay.wait() => bail!("中継が停止しました {:?}", status?),
        result = timeout(Duration::from_secs(45), check()), if args.check => result?,
        result = exit_request(), if !args.check => result,
    };
    let (a, b) = tokio::join!(relay.kill(), server.kill());
    a?;
    b?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accepts_a_real_http_listener() {
        assert_eq!(
            match_port(r#"{"event":"listen","socket":"http","port":8888}"#).unwrap(),
            8888
        );
        for line in [
            "{}",
            r#"{"event":"other","socket":"http","port":8888}"#,
            r#"{"event":"listen","socket":"other","port":8888}"#,
            r#"{"event":"listen","socket":"http","port":0}"#,
            r#"{"event":"listen","socket":"http","port":65536}"#,
        ] {
            assert!(match_port(line).is_err());
        }
    }
}
