# edge-strike 計測手順書

## 1. 全体像

```text
計測ボット ── WebSocket ──▶ 入口の Worker ── 部屋名で振り分け ──▶ DO (MatchRoom)
部屋内の全ボット ◀────────────── ティックごとに Snapshot を配信 ──────────────┘
```

時間の計測はすべてボットの単調時計で行う。本番の Workers の `Date.now()` と `performance.now()` は Spectre 対策で I/O の後にしか進まず、計算だけのループの計測値は 0 になる。`server_time_ms` は診断用。 [D](#出典)

## 2. 選んだ方式と理由

| 項目 | 選んだもの | 理由 | 出典 |
|---|---|---|---|
| メッセージ形式 | 自前の固定長リトルエンディアン（Snapshot は固定長の要素を人数分並べる） | 土台が管理する `shared/Cargo.toml` の依存を増やさず、`wasm32-unknown-unknown` でそのまま動く。小さく、サイズを事前に計算できる | [protocol.rs](../shared/src/protocol.rs)、[shared/Cargo.toml](../shared/Cargo.toml) |
| 往復遅延 | ボットが `seq` と単調時計の `client_time_us` を付ける。DO は値を解釈せず Ping → Pong、Input → Snapshot の `ack_input_seq` / `ack_client_time_us` で返す | 送受信の差をボットの同じ時計で測れる | [session.rs](../bot/src/session.rs)、[lib.rs](../server-do/src/lib.rs)、[room.rs](../server-do/src/room.rs) |
| ティック | DO 内の JS タイマー。部屋ごとに `timer=interval`（既定の `setInterval`）か `timer=timeout`（絶対目標時刻に合わせて `setTimeout` をかけ直す） | `interval` の整数 ms への丸めで 30 Hz → 33 ms（約 30.3 Hz）、60 Hz → 17 ms（約 58.8 Hz）。`timeout` は毎回目標時刻までの差を求め、遅れが大きいと過ぎた目標を飛ばす | [lib.rs](../server-do/src/lib.rs)、[A](#出典) |
| WebSocket | Hibernation API の `accept_web_socket` | タイマーが動く試合中は休止しない。待機中のタイマーはアイドル退去も防ぐ。全員が抜けるとタイマーを止め、休止・退去できる。接続の attachment に部屋設定とプレイヤー ID を保存し、DO 再起動時に残存接続から復元する（本番未確認）。標準 API の `accept()` では休止できない | [lib.rs](../server-do/src/lib.rs)、[B](#出典) |
| workers-rs 0.9.0 | Hibernation API と `wasm_bindgen` のタイマー束縛 | 手元の `durable.rs`、`websocket.rs` で `State::accept_web_socket`、`State::get_websockets`、`WebSocket::serialize_attachment`、`DurableObject::websocket_message` / `websocket_close` / `websocket_error` を確認。`#[durable_object(websocket)]` はマクロ側で確認。`delay.rs` のタイマーは `setTimeout`（解除は `clearTimeout`）で、`setInterval` は自前で束縛 | [workers-rs](https://github.com/cloudflare/workers-rs)、[lib.rs](../server-do/src/lib.rs) |

アラームは 1 DO に 1 つで、少なくとも 1 回実行され、失敗時は指数バックオフで再試行する。時刻は ms 精度で指定できるが、旧 KV ストレージの資料では通常は数 ms 以内、保守や障害で最大約 1 分遅れる場合がある。33 ms ごとに `setAlarm` をかけ直すと毎回ストレージに書くとみられ、間隔の保証もないため採用しなかった。 [A](#出典)

postcard / bincode は、可変長整数を使うと値でサイズが変わり、依存も増えるため採用しなかった。サイズの実測比較は未実施。

| 方向 | メッセージ | バイト数 |
|---|---|---:|
| ボット → DO | `Hello` | 3 |
| ボット → DO | `Input` | 30 |
| ボット → DO | `Ping` | 13 |
| DO → ボット | `Welcome` | 7 |
| DO → ボット | `Snapshot` | 28 + 23 × 人数（16 人なら 396） |
| DO → ボット | `Pong` | 21 |

## 3. ローカルで動かす

リポジトリのルートから実行する。クラウドのセッションでも可。初回の WASM ビルドには数分かかる。

```bash
rustup target add wasm32-unknown-unknown
cargo install "worker-build@^0.9"
cd server-do && npx wrangler dev --port 8787
```

別のターミナルで、リポジトリのルートから実行する。`/info` で試合中の設定やカウンターを見るには、ボットの実行中に呼ぶ。

```bash
export NO_PROXY=127.0.0.1,localhost
cargo run -p edge-bot -- --players 2 --duration-secs 10 --out out/bot.csv
curl -i http://127.0.0.1:8787/room/bench/info
```

プロキシの環境変数がある環境では `NO_PROXY=127.0.0.1,localhost` を付ける。ローカルの workerd では I/O がなくても時計が進むため、ローカルの数値は本番の代わりにならない。 [D](#出典)

### Windows(PowerShell)で動かす

2026-12-11、Windows 11、Windows PowerShell 5.1、Wrangler 4.173.1 で確かめた。Windows PowerShell 5.1 では `&&` が使えず、`curl` は `Invoke-WebRequest` の別名なので `curl.exe` と書く。環境変数は `export` の代わりに `$env:名前 = '値'` で設定する。

```powershell
rustup target add wasm32-unknown-unknown
cargo install "worker-build@^0.9"
$env:X_LOCAL_OBSERVABILITY = 'false'
Set-Location server-do
npx wrangler dev --port 8787
```

別のターミナルで、リポジトリのルートから実行する。

```powershell
cargo run --release -p edge-bot -- --players 2 --duration-secs 10 --out out/bot.csv
curl.exe -i http://127.0.0.1:8787/room/bench/info
```

- Wrangler 4.173.1 の `wrangler dev` は、既定でリクエストのトレースをローカルに記録する。WebSocket のメッセージも 1 件ずつ `hibernatableWebSocket` のスパンとして記録する（ボット約 10 回の実行で 30,740 件）。8 体以上では 150〜520 ms の配信停止が出た。`X_LOCAL_OBSERVABILITY=false` で記録を切ると停止は出なくなった（数値は §10）。bash では `X_LOCAL_OBSERVABILITY=false npx wrangler dev --port 8787` とする。変数名は Wrangler 4.173.1 の `wrangler-dist/cli.js` で確認した。§10 のクラウドの計測（Wrangler 4.172.1）で記録が有効だったかは未確認。
- Windows のローカル workerd では、タイマーが約 15.6 ms 刻みで発火するとみられる（トレースの記録なしの計測で、受信間隔が次の値に分かれた。刻みの出どころは未確認）。`timer=interval` の 33 ms は 31 ms か 47 ms、17 ms は 17〜18 ms か 31 ms になり、受信率が名目より大きく下がる。`timer=timeout` は絶対目標時刻に合わせ直すので、平均の間隔は名目どおりになる（30 Hz で受信率 100.00%）。Windows のローカルの `interval` の数値は、Linux のローカルとも本番とも比べられない。
- 初回の `wrangler dev` は、WASM のリリースビルドで待ち受け開始まで約 8 分かかった。2 回目は約 1.5 分。
- この手順書の bash のコードブロックは、Git for Windows の Git Bash ではそのまま動く。§3 の `export` と `curl -i`、§8 の `bench` 関数と #3 のループはローカルの URL で動作を確認した。§4 の `read -r -p` と `(cd … && …)`、#4 の `${MATCH_URL#wss://}` は構文だけ確認した。動かないのは #6 の `tc` だけ。

## 4. デプロイして測る（本人が実行）

この検証は issue #2 の注意に従い Workers Paid を前提とする。`wrangler.toml` の `name` は `edge-strike-match`。`wrangler deploy` は本人が打つ。Claude は実行しない。 [issue #2](https://github.com/otomatty/edge-strike/issues/2)、[wrangler.toml](../server-do/wrangler.toml)

リポジトリのルートで実行し、デプロイ後に表示された `workers.dev` のサブドメインを入力する。

```bash
(cd server-do && npx wrangler login && npx wrangler deploy)
read -r -p 'workers.dev のサブドメイン: ' subdomain
MATCH_URL="wss://edge-strike-match.${subdomain}.workers.dev"
cargo run --release -p edge-bot -- --url "$MATCH_URL" --players 2 --duration-secs 30
```

PowerShell では次のとおり。デプロイを伴うため、この PowerShell 版は未実行。

```powershell
Set-Location server-do
npx wrangler login
npx wrangler deploy
Set-Location ..
$subdomain = Read-Host 'workers.dev のサブドメイン'
$MATCH_URL = "wss://edge-strike-match.$subdomain.workers.dev"
cargo run --release -p edge-bot -- --url $MATCH_URL --players 2 --duration-secs 30
```

## 5. ボットの引数

出典は [main.rs](../bot/src/main.rs)、[session.rs](../bot/src/session.rs)、[constants.rs](../shared/src/constants.rs)。

| 引数 | 意味 | 既定 |
|---|---|---|
| `--url` | WebSocket のベース URL。部屋のパスとクエリはボットが付ける | `ws://127.0.0.1:8787` |
| `--players` | ボット数（1〜16） | `2` |
| `--tick-hz` | 要求する配信レート（30 / 60 Hz） | `30` |
| `--input-hz` | ボット 1 体あたりの Input 送信レート（1〜240 Hz） | `60` |
| `--duration-secs` | ウォームアップを含む計測時間（秒） | `30` |
| `--out` | CSV の出力先（既存ファイルは上書き） | `out/bot.csv` |
| `--room` | 部屋名 | `bench` |
| `--timer` | DO のタイマー（`interval` / `timeout`） | `interval` |
| `--rays` | 1 ティックあたりの追加レイ判定数（0〜4096） | `0` |
| `--rewind` | 当たり判定で参照する位置履歴の巻き戻し（0〜64 ティック） | `0` |
| `--hint` | DO の location hint | 指定なし |
| `--ping-hz` | ボット 1 体あたりの Ping 送信レート（0〜20 Hz、0 で停止） | `2` |
| `--fire-every` | Input 何件ごとに発砲するか（0 で停止） | `10` |
| `--stall-ms` | 受信停止を数えるしきい値（ms、超過で計上） | `200` |
| `--warmup-secs` | 計測開始後、要約の時間集計から外す秒数 | `1` |
| `--seed` | 入力生成の乱数シード。ボット番号を加えて使う | `1` |

## 6. サーバーの URL とクエリ

| GET パス | 応答 |
|---|---|
| `/health` | `ok` |
| `/room/{name}/ws` | WebSocket にアップグレードして `Welcome` を返す |
| `/room/{name}/info` | JSON の `tick_hz`、`timer`、`rays`、`rewind`、`players`、`tick`、`server_time_ms`、`inputs_received`、`snapshots_sent`。入口で拠点情報が取れれば `x-entry-colo` ヘッダーも付く |

部屋名は英数字・`_`・`-` の 1〜64 文字。部屋の設定は空の部屋に最初に入る接続で決まり、参加者がいる間は後続の接続で変わらない。全員が抜けると設定とカウンターは初期値に戻る。

| クエリ | 対象と指定値 | 既定 |
|---|---|---|
| `tick_hz` | `/ws`。30 / 60 Hz | `30` |
| `timer` | `/ws`。`interval` / `timeout` | `interval` |
| `rays` | `/ws`。追加のレイ判定数、0〜4096 | `0` |
| `rewind` | `/ws`。位置履歴の巻き戻し、0〜64 ティック | `0` |
| `hint` | `/ws` と `/info`。入口の形式チェックは英小文字・`-` の 1〜16 文字。配置に効くのは DO への最初の `get()` だけ | 指定なし |

| HTTP / 切断コード | 条件 |
|---|---|
| HTTP `400` | 部屋名や `hint` の形式が不正、または空の部屋への接続で設定値が不正 |
| HTTP `426` | `/ws` に WebSocket の Upgrade がない |
| HTTP `503` | 部屋が満員（16 人） |
| WS `4000` | `Hello` のプロトコルバージョンが不一致 |
| WS `4001` | 不正なバイナリメッセージ、またはテキストメッセージ |

出典は [lib.rs](../server-do/src/lib.rs)、[room.rs](../server-do/src/room.rs)、[G](#出典)。

## 7. CSV の列と要約の読み方

| 列 | 意味 | どの `kind` で入るか |
|---|---|---|
| `t_ms` | ボットプロセス起動時の基準からの経過（ms） | 全行 |
| `bot` | ボット番号（0 始まり） | 全行 |
| `player_id` | `Welcome` で割り当てられた ID | 全種別。割り当て前は空欄 |
| `kind` | 記録の種類。`gap_at_start` は最初の `snapshot` の直前に同じ受信時刻で記録する。`gap_at_end` は直後の `closed` / `error` と同じ終了時刻で記録する | 全行 |
| `server_tick` | 受信した Snapshot のティック番号。`gap_at_start` は最初、`gap_at_end` は最後に受信した番号（受信なしなら空欄） | `snapshot`、`gap_at_start`、`gap_at_end` |
| `tick_gap` | 同じボットの前回受信からのティック番号差 | `snapshot`（初回は空欄） |
| `interval_ms` | 前回 Snapshot 受信からの間隔。`gap_at_start` は計測開始と準備中の最後の受信のうち遅い方から初回受信まで。`gap_at_end` は最後の受信から終了まで（受信なしなら計測開始から） | `snapshot`（初回は空欄）、`gap_at_start`、`gap_at_end` |
| `rtt_ms` | 接続開始から Welcome 受信まで、または Ping から Pong まで | `connected`、`pong`（差を計算できたとき） |
| `ack_delay_ms` | Input 送信から、その ack を含む Snapshot 受信まで | `snapshot`（ack の連番が増え、差を計算できたとき） |
| `bytes` | 受信したバイナリメッセージのバイト数 | `snapshot`、`pong` |
| `players` | Snapshot に含まれる人数 | `snapshot` |
| `hits` | そのティックで命中と判定した数 | `snapshot` |
| `seq` | ack の入力連番（未受信なら 0）、または Ping の連番 | `snapshot`、`pong` |
| `server_time_ms` | 診断用のサーバー壁時計（ms） | `snapshot`、`pong` |
| `detail` | `tick_hz=…`、切断理由、またはエラー内容 | `connected`、`closed`、`error` |

| 要約の指標 | 読み方 |
|---|---|
| 受信間隔 | 同じボットが連続して受け取った Snapshot の間隔 |
| 往復遅延 | アプリの Ping 送信から Pong 受信まで。接続時の `rtt_ms` は含めない |
| 入力の反映までの時間 | Input 送信から新しい ack を含む Snapshot の受信まで。ティック待ちも含む |

要約の時間集計は記録時刻が `--warmup-secs` 経過後の行を対象にする。百分位は最近傍順位法で、昇順の `ceil(p × n / 100)` 番目（`p` は百分率）。Snapshot 期待件数は `名目の --tick-hz × 対象秒数 × 接続成功数`。ウォームアップ後の対象秒数は `max(0, duration-secs − warmup-secs)`。

最長の受信間隔と停止の回数は、開始から最初の受信までと、最後の受信から終了までの無音も含む。受信間隔の分布は計測中の連続する Snapshot の間隔だけで集計する。

`gap_at_start` と `gap_at_end` は、区間の終点がウォームアップ終了時刻以降なら区間全体を集計し、終点がそれより前なら除く。

出典は [record.rs](../bot/src/record.rs)、[stats.rs](../bot/src/stats.rs)、[session.rs](../bot/src/session.rs)。

## 8. #3〜#8 をどう測るか

リポジトリのルートで、§4 の `MATCH_URL` を設定したターミナルに貼る。各計測は専用の部屋名と CSV を使う。

```bash
run_id=$(date -u +%Y%m%dT%H%M%SZ)
bench() {
  local room="${1}-${run_id}"
  shift
  cargo run --release -p edge-bot -- --url "$MATCH_URL" --room "$room" --out "out/${room}.csv" "$@"
}
```

| issue | 測るもの | コマンド例 | 見る値 |
|---|---|---|---|
| [#3](https://github.com/otomatty/edge-strike/issues/3) | 30 / 60 Hz × `interval` / `timeout`。各 600 秒 | 下の #3 | 受信間隔の中央値・p99・最大 |
| [#4](https://github.com/otomatty/edge-strike/issues/4) | 東京の家庭用回線とモバイル回線で、それぞれ `--hint apac-ne` あり・なしを比較 | 下の #4 | 往復遅延の中央値・p99 |
| [#5](https://github.com/otomatty/edge-strike/issues/5) | 2 / 4 / 8 / 12 / 16 人 × Input 30 / 60 Hz（配信 30 Hz） | 下の #5 | #3 の指標、途中切断数、CSV の `error` / `closed` の `detail` に `overloaded` が出るか |
| [#6](https://github.com/otomatty/edge-strike/issues/6) | ボット側 PC で損失 3%・遅延 20 ms | 下の #6。macOS は Network Link Conditioner で同じ条件を適用し、`bench loss --stall-ms 200` を実行してから解除 | 最長の受信間隔、200 ms を超えた停止回数（どちらも `gap_at_start` と `gap_at_end` を含む）、終了まで 200 ms を超えて止まったボット数 |
| [#7](https://github.com/otomatty/edge-strike/issues/7) | 8 人で `rays` 0 / 200 / 1000 / 4096 × `rewind` 0 / 6 / 12 | 下の #7 | 受信間隔の伸び、ダッシュボードの CPU 時間 |
| [#8](https://github.com/otomatty/edge-strike/issues/8) | 600 秒を 1 回 | `bench cost --duration-secs 600` | 要約の「DO リクエスト数の見積もり」とダッシュボードのリクエスト数・duration |

```bash
# #3
for hz in 30 60; do
  for timer in interval timeout; do
    bench "tick-${hz}-${timer}" --tick-hz "$hz" --timer "$timer" --duration-secs 600
  done
done
```

```bash
# #4。家庭用回線とモバイル回線に接続した状態でそれぞれ実行
run_id=$(date -u +%Y%m%dT%H%M%SZ)
bench tokyo-default
bench tokyo-apac-ne --hint apac-ne
curl -i "https://${MATCH_URL#wss://}/room/tokyo-apac-ne-${run_id}/info"
```

#4 は指定あり・なしで別々の未使用の部屋名を使い、ボットを先に接続する。`/info` も DO を取得するため、確認は接続後に行う。`apac-ne` は北東アジア太平洋で、`apac-se` とともに `apac` より細かい指定。hint は指定地域からの遅延が小さくなるように配置先を選ぶ目安で、指定地への配置は保証されない。指定なしなら最初のリクエストに近い場所に作られる。`x-entry-colo` は入口 Worker の拠点を示す。DO の拠点を直接返す実装はなく、ダッシュボードでの確認は未確認。 [G](#出典)

```bash
# #5
for players in 2 4 8 12 16; do
  for hz in 30 60; do
    bench "players-${players}-${hz}" --players "$players" --tick-hz 30 --input-hz "$hz"
  done
done
```

```bash
# #6。Linux のボット側 PC で対象インターフェース名を入力
read -r -p 'ネットワークインターフェース名: ' net_if
if sudo tc qdisc add dev "$net_if" root netem loss 3% delay 20ms; then
  bench loss --stall-ms 200
  sudo tc qdisc del dev "$net_if" root
fi
```

```bash
# #7
for rays in 0 200 1000 4096; do
  for rewind in 0 6 12; do
    bench "cpu-${rays}-${rewind}" --players 8 --rays "$rays" --rewind "$rewind"
  done
done
```

`rays` は毎ティック [hitscan](../shared/src/hit.rs) を追加実行する。`rewind` は履歴にある範囲で過去の位置を参照する。本番の DO 自身の時計では CPU 時間を測れない。ローカルの `wrangler dev` では時計が進むので CPU プロファイルを取れる。メモリ使用量を測る実装はなく、ダッシュボードでの確認は未確認。 [room.rs](../server-do/src/room.rs)、[D](#出典)

### PowerShell で測る

§4 の PowerShell 版で `$MATCH_URL` を設定したターミナルに貼る。`bench` 関数と #3 のループは、ローカルの `ws://127.0.0.1:8787` に向けて動作を確かめた（2026-12-11）。本番に向けた実行は未実施。

```powershell
$run_id = (Get-Date).ToUniversalTime().ToString('yyyyMMddTHHmmssZ')
function bench {
  $room = "$($args[0])-$run_id"
  $rest = @($args | Select-Object -Skip 1)
  cargo run --release -p edge-bot -- --url $MATCH_URL --room $room --out "out/$room.csv" @rest
}
```

```powershell
# #3
foreach ($hz in 30, 60) {
  foreach ($timer in 'interval', 'timeout') {
    bench "tick-$hz-$timer" --tick-hz $hz --timer $timer --duration-secs 600
  }
}
```

```powershell
# #4。家庭用回線とモバイル回線に接続した状態でそれぞれ実行
$run_id = (Get-Date).ToUniversalTime().ToString('yyyyMMddTHHmmssZ')
bench tokyo-default
bench tokyo-apac-ne --hint apac-ne
curl.exe -i "$($MATCH_URL -replace '^ws', 'http')/room/tokyo-apac-ne-$run_id/info"
```

```powershell
# #5
foreach ($players in 2, 4, 8, 12, 16) {
  foreach ($hz in 30, 60) {
    bench "players-$players-$hz" --players $players --tick-hz 30 --input-hz $hz
  }
}
```

```powershell
# #7
foreach ($rays in 0, 200, 1000, 4096) {
  foreach ($rewind in 0, 6, 12) {
    bench "cpu-$rays-$rewind" --players 8 --rays $rays --rewind $rewind
  }
}
```

```powershell
# #8
bench cost --duration-secs 600
```

#6 の `tc` は Linux のコマンドで、Windows にはない。Windows で損失 3%・遅延 20 ms を再現する方法は未確認。Linux か macOS の PC から測るか、Windows で使える手段を別途確かめる。

### #8 の試算

| 項目 | 式・単価 |
|---|---|
| ボットの DO リクエスト見積もり | `接続成功数 + (送信 Hello + Input + Ping) / 20` |
| DO リクエスト超過分 | `max(0, 月間の課金換算リクエスト数 − 1,000,000) / 1,000,000 × $0.15` |
| DO duration 超過分 | `max(0, 月間 duration [GB-s] − 400,000) / 1,000,000 × $12.50` |

Workers Paid の月間込み枠を引き、超過 2 項目を足す概算。WebSocket は接続作成を 1 リクエスト、DO の受信メッセージ 20 件を課金上の 1 リクエストと数え、DO からの送信は無料。ダッシュボードの実測はこの 20:1 換算前。 [E](#出典)、[stats.rs](../bot/src/stats.rs)

## 9. #9 の仮の合格ラインとの対応

| 合格ライン | 対応する要約の値 |
|---|---|
| 30 Hz 配信で受信間隔の p99 が 50 ms 以内 | #3 の「受信間隔」p99 |
| 東京からの往復遅延が中央値 50 ms 以内・p99 120 ms 以内 | #4 の「往復遅延」中央値・p99 |
| 8 人・30 Hz で余裕を持って動く | #5 の接続成功数・途中切断数、受信間隔の中央値・p99・最大、Snapshot 受信率。「余裕」の数値基準は未確認 |
| 損失 3% で受信停止が 200 ms を超えない | #6 の「最長の受信間隔」が 200 ms 以下、「200 ms を超えた停止」が 0 回。途中切断も確認する |

## 10. ローカルで確かめた結果

2026-12-10、クラウドのセッション、Wrangler 4.172.1 のローカル workerd。単位は ms。本番の数値ではない。

| 条件 | 受信間隔 中央値 / p95 / p99 / 最大 | 往復遅延 中央値 / p99 | 入力の反映 中央値 / p99 | Snapshot 受信率 |
|---|---|---|---|---|
| 2 体、30Hz、`timer=interval`、10 秒 | 34.12 / 35.04 / 35.93 / 36.31 | 1.08 / 3.13 | 9.28 / 18.85 | 97.78%(名目 30Hz に対して) |
| 2 体、60Hz、`timer=interval`、5 秒 | 18.16 / 18.98 / 20.62 / 24.38 | 1.26 / 2.14 | 10.13 / 18.51 | (約 92%。タイマーが 17ms に丸められ、実測は約 18ms 間隔) |
| 8 体、60Hz、`timer=timeout`、`rays=500`、`rewind=6`、10 秒 | 16.66 / 18.06 / 19.08 / 23.27 | 1.65 / 17.24 | 17.47 / 19.48 | 100.00% |

ボットで `TCP_NODELAY` を有効にする前は、Nagle のアルゴリズムで小さな送信が次の Snapshot まで待たされ、localhost でも往復遅延が 0.9〜34 ms にばらついた。本番のクライアントでも `TCP_NODELAY` が要る。

```csv
t_ms,bot,player_id,kind,server_tick,tick_gap,interval_ms,rtt_ms,ack_delay_ms,bytes,players,hits,seq,server_time_ms,detail
25.734,0,0,connected,,,,23.510,,,,,,,tick_hz=30
59.690,1,1,connected,,,,7.751,,,,,,,tick_hz=30
93.418,1,1,snapshot,2,,,,,74,2,0,0,1796893551665,
127.363,1,1,snapshot,3,1,33.945,,33.985,74,2,0,3,1796893551699,
```

### Windows のローカルで確かめた結果

2026-12-11、Windows 11 のローカル PC（論理 16 コア）、Wrangler 4.173.1 のローカル workerd。ボットは `--release` で実行した。単位は ms。本番の数値ではない。同じ PC で Bevy のクライアントとブラウザーが動いていた（計測の合間に測った CPU 使用率は 7〜29%）。

`X_LOCAL_OBSERVABILITY=false`（トレースの記録なし）。

| 条件 | 受信間隔 中央値 / p95 / p99 / 最大 | 往復遅延 中央値 / p99 | 入力の反映 中央値 / p99 | Snapshot 受信率 |
|---|---|---|---|---|
| 2 体、30Hz、`timer=interval`、10 秒 | 45.46 / 48.08 / 48.59 / 51.96 | 2.35 / 4.41 | 16.82 / 33.90 | 78.89% |
| 2 体、60Hz、`timer=interval`、5 秒 | 30.51 / 32.11 / 32.99 / 33.42 | 2.14 / 4.07 | 16.83 / 33.26 | 60.83% |
| 8 体、60Hz、`timer=timeout`、`rays=500`、`rewind=6`、10 秒(1 回目) | 16.06 / 28.54 / 31.48 / 58.12 | 4.57 / 8.35 | 17.55 / 27.88 | 98.33% |
| 同上(2 回目) | 16.03 / 28.04 / 30.36 / 71.08 | 4.47 / 9.82 | 17.56 / 21.30 | 99.63% |
| 16 体、30Hz、`timer=interval`、10 秒 | 37.13 / 47.30 / 48.72 / 89.50 | 6.34 / 13.91 | 17.69 / 39.30 | 84.81% |

4 条件とも接続成功は全数、途中切断は 0 体、200 ms を超えた停止は 0 回。2 体・30Hz・`timer=timeout`・10 秒では、受信間隔の中央値 31.79、p99 47.68、最大 48.29、受信率 100.00%。

既定（トレースの記録あり）。

| 条件 | 受信間隔 中央値 / p95 / p99 / 最大 | 往復遅延 中央値 / p99 | 入力の反映 中央値 / p99 | Snapshot 受信率 |
|---|---|---|---|---|
| 2 体、30Hz、`timer=interval`、10 秒 | 36.96 / 41.41 / 43.83 / 49.10 | 4.26 / 15.77 | 16.50 / 40.27 | 89.63% |
| 2 体、60Hz、`timer=interval`、5 秒 | 21.86 / 32.35 / 33.28 / 33.53 | 3.92 / 13.33 | 19.63 / 33.48 | 73.33% |
| 8 体、60Hz、`timer=timeout`、`rays=500`、`rewind=6`、10 秒(1 回目) | 17.03 / 29.21 / 81.88 / 315.08 | 12.84 / 133.88 | 18.30 / 71.60 | 85.93% |
| 同上(2 回目) | 17.54 / 30.90 / 76.66 / 148.35 | 13.67 / 113.19 | 22.35 / 98.60 | 84.81% |
| 同上(3 回目) | 17.38 / 40.90 / 154.01 / 444.74 | 21.22 / 264.10 | 22.81 / 117.60 | 72.22% |
| 16 体、30Hz、`timer=interval`、10 秒 | 71.29 / 167.66 / 243.75 / 250.88 | 44.14 / 145.25 | 66.57 / 189.70 | 41.48% |

記録ありでは、8 体の 3 回のうち 2 回と 16 体で 200 ms を超える停止が出た。`rays=0`・`rewind=0` の 8 体でも最大 446 ms の停止が出たので、原因はレイ判定の負荷ではない。途中切断はどの条件でも 0 体。

記録ありの 2 体では `interval` の間隔が記録なしより短い。理由は未確認。クラウドの表との差のうち、`interval` の間隔と受信率は Windows のタイマーの刻み（§3）による。

§6 の応答も同じ環境で確かめた。`/health` は `ok`、実行中の `/info` は 9 項目の JSON と `x-entry-colo: NRT` を返した。不正な部屋名・不正な `hint`・空の部屋への不正な設定値は 400、Upgrade のない `/ws` は 426、16 人の部屋への 17 本目は 503 だった。版の違う `Hello` は WS 4000、テキストと不正なバイナリは WS 4001 だった。参加者がいる部屋に別の設定で入ると、先の設定（`Welcome` の `tick_hz`）のままだった。全員が抜けると `/info` は初期値に戻った。

## 11. 未確認の点

- 実際の Cloudflare 上での挙動すべて。ティックの揺れ、休止と復元、location hint と実際の DO の拠点、`x-entry-colo`、`overloaded` の出方、CPU・メモリのダッシュボード表示、課金の実測を含む。
- `wss://` での接続、パケットロス時の挙動、10 分間の連続計測。
- issue #5・#7 の「1 DO あたり毎秒約 1,000 リクエストが目安」「メモリ 128 MB」は再確認していない。 [F](#出典)
- location hint の `wnam` など、アジア太平洋以外の値の一覧。
- クラウドのセッションから `developers.cloudflare.com` に直接つなげなかったため、Cloudflare の資料は Web 検索結果の要約と引用で確認した。本人が各ページを開いて確かめ直す。
- Windows での #6（損失 3%・遅延 20 ms）の再現方法。§4 と §8 の PowerShell 版のうち、デプロイと本番に向けた実行。
- ローカルの `wrangler dev` では、426 の応答に `Upgrade: websocket` ヘッダーが付かなかった（[lib.rs](../server-do/src/lib.rs) では付けている）。本番で付くかは未確認。
- Windows のボットで、入力の送信間隔がタイマーの刻みの影響を受けていないか（送信件数は名目どおりだった）。

## 12. 出典

<a id="出典"></a>

確認日 2026-12-10。F の制限値は未確認。issue の計測条件とローカル結果は依頼時の記録による。

| 参照 | URL |
|---|---|
| A アラーム | [Alarms](https://developers.cloudflare.com/durable-objects/api/alarms/)、[Rules of Durable Objects](https://developers.cloudflare.com/durable-objects/best-practices/rules-of-durable-objects/)、[旧 KV ストレージ API](https://developers.cloudflare.com/durable-objects/api/legacy-kv-storage-api/) |
| B 休止 | [Durable Object lifecycle](https://developers.cloudflare.com/durable-objects/concepts/durable-object-lifecycle/)、[Use WebSockets](https://developers.cloudflare.com/durable-objects/best-practices/websockets/) |
| D 時計 | [Performance](https://developers.cloudflare.com/workers/runtime-apis/performance/)、[Security model](https://developers.cloudflare.com/workers/reference/security-model/) |
| E 料金 | [Durable Objects pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/) |
| F 制限（未確認） | [Durable Objects limits](https://developers.cloudflare.com/durable-objects/platform/limits/) |
| G 配置 | [Data location](https://developers.cloudflare.com/durable-objects/reference/data-location/)、[新しい Asia-Pacific location hints](https://developers.cloudflare.com/changelog/post/2026-06-19-apac-ne-apac-se-location-hints/) |
| workers-rs | [workers-rs](https://github.com/cloudflare/workers-rs)（手元の `worker-0.9.0` と `worker-macros-0.9.0` を確認） |
| 計測条件 | [issue #2](https://github.com/otomatty/edge-strike/issues/2)、[issue #9](https://github.com/otomatty/edge-strike/issues/9) |
