//! 使い捨ての Linux ゲスト専用。8 組の仮想シリアルをそれぞれ TCP で結ぶ。
use std::{
    fs::OpenOptions,
    io::{self, BufRead},
    net::{Ipv4Addr, TcpListener, TcpStream},
    process::{self, Command},
    thread,
};

fn attach(port: usize, socket: TcpStream) -> io::Result<()> {
    socket.set_nodelay(true)?;
    let stream = OpenOptions::new()
        .read(true)
        .write(true)
        .open(format!("/dev/vport0p{port}"))?;
    let incoming = stream.try_clone()?;
    let outgoing = socket.try_clone()?;
    thread::spawn(move || forward(incoming, outgoing));
    thread::spawn(move || forward(socket, stream));
    Ok(())
}

fn forward(mut reader: impl io::Read, mut writer: impl io::Write) {
    if let Err(error) = io::copy(&mut reader, &mut writer) {
        eprintln!("中継エラー {error}");
        process::exit(1);
    }
}

fn tc(args: &[&str]) -> io::Result<()> {
    if !Command::new("/bin/traffic-control")
        .args(args)
        .status()?
        .success()
    {
        return Err(io::Error::other("ゲストの tc に失敗しました"));
    }
    Ok(())
}

fn main() -> io::Result<()> {
    // ホストから直接起動しても設定を変えない。
    if process::id() != 1 || !std::path::Path::new("/dev/vport0p16").exists() {
        return Err(io::Error::other("専用ゲストの init として実行してください"));
    }
    let mut control = io::stdin().lock().lines();
    println!("WAITING");
    if control.next().transpose()?.as_deref() != Some("go") {
        return Err(io::Error::other("ホストの準備ができていません"));
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 8787))?;
    for i in 0..8 {
        let left = TcpStream::connect(listener.local_addr()?)?;
        let (right, _) = listener.accept()?;
        attach(2 * i + 1, left)?;
        attach(2 * i + 2, right)?;
    }
    // 送信側 TCP のキュー制御から切り離すため、lo の受信側で IFB に転送する。
    // 確立済みの TCP 接続の両方向。データと ACK はそれぞれ一度だけ通る。
    let args: Vec<_> = std::env::args().collect();
    let [_, loss, seed] = args.as_slice() else {
        return Err(io::Error::other("損失率とシードを指定してください"));
    };
    tc(&["qdisc", "add", "dev", "lo", "ingress"])?;
    tc(&[
        "filter", "add", "dev", "lo", "ingress", "matchall", "action", "mirred", "egress",
        "redirect", "dev", "ifb0",
    ])?;
    tc(&[
        "qdisc",
        "add",
        "dev",
        "ifb0",
        "root",
        "netem",
        "delay",
        "20ms",
        "loss",
        &format!("{loss}%"),
        "seed",
        seed,
    ])?;
    tc(&["-s", "qdisc", "show", "dev", "ifb0"])?;
    println!("MEASURE_READY");
    if control.next().transpose()?.as_deref() == Some("stats") {
        tc(&["-s", "qdisc", "show", "dev", "ifb0"])?;
        println!("STATS_READ");
    }
    // 最終行をホストが読んで QEMU を終了するまで init を生かす。
    control.next().transpose()?;
    Ok(())
}
