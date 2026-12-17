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
| WebSocket | Hibernation API の `accept_web_socket` | タイマーが動く試合中は休止しない。待機中のタイマーはアイドル退去も防ぐ。最後の参加者が抜けると試合のタイマーを止める。確認待ちのタイマーもなくなると休止・退去できる。接続の attachment に確認済みのバージョン・部屋設定・プレイヤー ID を保存し、DO 再起動時に残存接続から復元する（本番未確認）。標準 API の `accept()` では休止できない | [lib.rs](../server-do/src/lib.rs)、[B](#出典) |
| workers-rs 0.9.0 | Hibernation API と `wasm_bindgen` のタイマー束縛 | 手元の `durable.rs`、`websocket.rs` で `State::accept_web_socket`、`State::get_websockets`、`WebSocket::serialize_attachment`、`DurableObject::websocket_message` / `websocket_close` / `websocket_error` を確認。`#[durable_object(websocket)]` はマクロ側で確認。`delay.rs` のタイマーは `setTimeout`（解除は `clearTimeout`）で、`setInterval` は自前で束縛 | [workers-rs](https://github.com/cloudflare/workers-rs)、[lib.rs](../server-do/src/lib.rs) |

アラームは 1 DO に 1 つで、少なくとも 1 回実行され、失敗時は指数バックオフで再試行する。時刻は ms 精度で指定できるが、旧 KV ストレージの資料では通常は数 ms 以内、保守や障害で最大約 1 分遅れる場合がある。33 ms ごとに `setAlarm` をかけ直すと毎回ストレージに書くとみられ、間隔の保証もないため採用しなかった。 [A](#出典)

`timer=timeout` が遅れて予定を飛ばしたときは、飛ばした数だけ部屋のティック番号を進める。次の Snapshot の番号は `前回 + 1 + 飛ばした数` になり、ボットの `tick_gap` と要約の「飛んだティック数の合計」で分かる。Snapshot の長さを変えずに済み、どの時点で飛んだかがボットの CSV に残るので、この方法にした。`/info` の `ticks_skipped` にも累計を出すが、全員が抜けると 0 に戻るので、読めるのは実行中だけ。飛ばした分のシミュレーションは進めない（移動は 1 ティック分のまま）。`timer=interval` には予定を飛ばす処理がなく、遅れは受信間隔の伸びとしてだけ見える。 [lib.rs](../server-do/src/lib.rs)、[room.rs](../server-do/src/room.rs)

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

ここでは既定の WebSocket 直結を使う。案 B の `--transport realtime` の手順と試験範囲は [中継とボットの使い方](realtime.md) を参照。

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
- この手順書の bash のコードブロックは、Git for Windows の Git Bash ではそのまま動く。§3 の `export` と `curl -i`、§8 の `bench` 関数と #3 のループはローカルの URL で動作を確認した。§4 の `read -r -p` と `(cd … && …)`、#4 の `${MATCH_URL#wss://}` は構文だけ確認した。#6 の仮想回線の試験は Linux x86-64 で行う。

## 4. デプロイ後に測る

この検証は issue #2 の注意に従い Workers Paid を前提とする。`wrangler.toml` の `name` は `edge-strike-match`。対象の変更を main にマージすると GitHub Actions が自動でデプロイする。 [issue #2](https://github.com/otomatty/edge-strike/issues/2)、[wrangler.toml](../server-do/wrangler.toml)、[デプロイ手順](deploy.md)

Actions の実行結果の要約に表示された `https://edge-strike-match.<サブドメイン>.workers.dev` からサブドメインを確認する。ローカル PC でリポジトリのルートから実行し、そのサブドメインを入力する。

```bash
read -r -p 'workers.dev のサブドメイン: ' subdomain
MATCH_URL="wss://edge-strike-match.${subdomain}.workers.dev"
cargo run --release -p edge-bot -- --url "$MATCH_URL" --players 2 --duration-secs 30
```

PowerShell では次のとおり。本番 URL を使うこの手順は未実行。

```powershell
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
| `--estimate-cost` | 成功した計測1回を1試合として、月1,000・10,000試合の DO 費用と、案 B では [SFU の通信量と費用](realtime-cost.md)も表示する | 無効 |
| `--out` | CSV の出力先（既存ファイルは上書き） | `out/bot.csv` |
| `--room` | 部屋名 | `bench` |
| `--timer` | DO のタイマー（`interval` / `timeout`） | `interval` |
| `--rays` | 1 ティックあたりの追加レイ判定数（0〜4096） | `0` |
| `--rewind` | ラグ補償を模した巻き戻し（0〜64 ティック）。0 では位置履歴を使わない。1 以上では射撃・負荷用レイごとに標的を過去の位置へ補間する（§8） | `0` |
| `--hint` | DO の location hint | 指定なし |
| `--ping-hz` | ボット 1 体あたりの Ping 送信レート（0〜20 Hz、0 で停止） | `2` |
| `--ping-timeout-ms` | Pong を待つ期限（1〜60000 ms）。超えた Ping は未応答に数える。Ping は計測終了の期限ぶん前までしか送らない | `1000` |
| `--fire-every` | Input 何件ごとに発砲するか（0 で停止） | `10` |
| `--stall-ms` | 受信停止を数えるしきい値（ms、超過で計上） | `200` |
| `--warmup-secs` | 計測開始後、要約の時間集計から外す秒数 | `1` |
| `--seed` | 入力生成の乱数シード。ボット番号を加えて使う | `1` |

## 6. サーバーの URL とクエリ

WebSocket 接続後は 10 秒以内に、最初の 1 件としてサーバーと同じバージョンの `Hello` を送る。確認に成功すると参加枠が決まり、`Welcome`、続いて `Snapshot` を受け取れる。確認前の接続は `/info` の `players` に含めず、試合の設定を確定したりティックを開始したりしない。既存のボットは接続直後に送信する。これは通信形式の確認であり、利用者の認証は行わない。

10 秒はサーバーが切断を開始するまでの期限で、相手側で接続の終了を観測するまでにはさらに時間がかかる場合がある。サーバーの復元時に確認済みのバージョンが残っていない場合（導入前の接続を含む）は再接続して `Hello` からやり直す。

| GET パス | 応答 |
|---|---|
| `/health` | `ok` |
| `/room/{name}/ws` | WebSocket にアップグレードして `Welcome` を返す |
| `/room/{name}/info` | JSON の `map`、`tick_hz`、`timer`、`rays`、`rewind`、`players`、`tick`、`server_time_ms`、`inputs_received`、`snapshots_sent`、`ticks_skipped`（`timer=timeout` が飛ばした予定の累計）。入口で拠点情報が取れれば `x-entry-colo` ヘッダーも付く |

既存のベンチマークは `map` を指定せずに行う。別名の空の部屋で `/room/port/ws?map=basin&tick_hz=60` を指定すると、デスクトップの1対1と同じ出撃位置、移動の計算、遮蔽物、姿勢を使って配置を確認できる。上限は2人で、負荷計測用の `rays` と `rewind` は0のみ対応する。この部屋でも通信形式は計測用のまま。体力や得点の配信は含まない。

部屋名は英数字・`_`・`-` の 1〜64 文字。部屋の設定は空の部屋に最初に入る接続で決まり、参加者がいる間は後続の接続で変わらない。全員が抜けると設定とカウンターは初期値に戻る。

| クエリ | 対象と指定値 | 既定 |
|---|---|---|
| `map` | `/ws`。`benchmark`（従来の計測） / `basin`（2人で船溜まりの配置を確認） | `benchmark` |
| `tick_hz` | `/ws`。30 / 60 Hz | `30` |
| `timer` | `/ws`。`interval` / `timeout` | `interval` |
| `rays` | `/ws`。追加のレイ判定数、0〜4096 | `0` |
| `rewind` | `/ws`。ラグ補償を模した巻き戻し、0〜64 ティック | `0` |
| `hint` | `/ws` と `/info`。入口の形式チェックは英小文字・`-` の 1〜16 文字。配置に効くのは DO への最初の `get()` だけ | 指定なし |

| HTTP / 切断コード | 条件 |
|---|---|
| HTTP `400` | 部屋名や `hint` の形式が不正、または空の部屋への接続で設定値が不正 |
| HTTP `426` | `/ws` に WebSocket の Upgrade がない |
| HTTP `503` | 部屋が満員、または `Hello` 待ちが既に 16 件 |
| WS `4000` | `Hello` のプロトコルバージョンが不一致 |
| WS `4001` | 不正なバイナリメッセージ、またはテキストメッセージ |
| WS `4002` | `Hello` より先に別のメッセージ、`Hello` の重複、期限切れ、または接続の再確認が必要 |
| WS `4003` | 接続から `Hello` の間に部屋が満員になった |

§3 のローカルサーバーを起動した状態で、リポジトリのルートから Node.js 24 の `node --test tools/measurement/check-handshake.mjs` を実行すると、未確認・重複・期限切れ・満員と通常の通信を確認できる。

出典は [lib.rs](../server-do/src/lib.rs)、[handshake.rs](../server-do/src/handshake.rs)、[room.rs](../server-do/src/room.rs)、[G](#出典)。

## 7. CSV の列と要約の読み方

| 列 | 意味 | どの `kind` で入るか |
|---|---|---|
| `t_ms` | ボットプロセス起動時の基準からの経過（ms） | 全行 |
| `bot` | ボット番号（0 始まり） | 全行 |
| `player_id` | `Welcome` で割り当てられた ID | 全種別。割り当て前は空欄 |
| `kind` | 記録の種類。`gap_at_start` は最初の `snapshot` の直前に同じ受信時刻で記録する。`gap_at_end` は直後の `closed` / `error` と同じ終了時刻で記録する。`ping_timeout` は、Ping が `--ping-timeout-ms` 以内に返らなかったとき（検出した時刻）と、計測終了・切断の時点で未応答だったとき（終了時刻）に記録する | 全行 |
| `server_tick` | 受信した Snapshot のティック番号。`gap_at_start` は最初、`gap_at_end` は最後に受信した番号（受信なしなら空欄） | `snapshot`、`gap_at_start`、`gap_at_end` |
| `tick_gap` | 同じボットの前回受信からのティック番号差。`timer=timeout` が予定を飛ばすと `1 + 飛ばした数` になる | `snapshot`（初回は空欄） |
| `interval_ms` | 前回 Snapshot 受信からの間隔。`gap_at_start` は計測開始から初回受信まで。`gap_at_end` は最後の受信から終了まで（受信なしなら計測開始から） | `snapshot`（初回は空欄）、`gap_at_start`、`gap_at_end` |
| `rtt_ms` | 接続開始から Welcome 受信まで、または Ping から Pong まで | `connected`、`pong`（差を計算できたとき） |
| `ack_delay_ms` | Input 送信から、その ack を含む Snapshot 受信まで | `snapshot`（ack の連番が増え、差を計算できたとき） |
| `bytes` | 受信したバイナリメッセージのバイト数 | `snapshot`、`pong` |
| `players` | Snapshot に含まれる人数 | `snapshot` |
| `hits` | そのティックで命中と判定した数 | `snapshot` |
| `seq` | ack の入力連番（未受信なら 0）、または Ping の連番 | `snapshot`、`pong`、`ping_timeout` |
| `server_time_ms` | 診断用のサーバー壁時計（ms） | `snapshot`、`pong` |
| `detail` | `tick_hz=…`、切断理由、エラー内容、`late`（期限後に届いた Pong）、または `timeout_ms=…`（未応答にした Ping の期限） | `connected`、`closed`、`error`、`pong`（期限後だけ）、`ping_timeout` |

| 要約の指標 | 読み方 |
|---|---|
| 受信間隔 | 同じボットが連続して受け取った Snapshot の間隔 |
| 50 ms 超の受信間隔 | 受信間隔が [#3](https://github.com/otomatty/edge-strike/issues/3) の目安を超えた件数と内訳。分母は「受信間隔」の件数で、試合の両端を含めない。受信間隔が0件の場合は行を省く |
| 往復遅延 | アプリの Ping 送信から Pong 受信まで。接続時の `rtt_ms` は含めない |
| 入力の反映までの時間 | Input 送信から新しい ack を含む Snapshot の受信まで。ティック待ちも含む |
| ボットごとの受信間隔 p99 の最悪値 | ボットごとにウォームアップ後の受信間隔の p99 を求めた中の最大。全体の p99 に埋もれる 1 体の不調を見る |
| ボットごとの Snapshot 受信率の最悪値 | ボットごとの `ウォームアップ後の受信件数 ÷ (名目の --tick-hz × 対象秒数)` の最小。1 件も受け取っていない接続済みのボットは 0% |
| 飛んだティック数の合計 | ウォームアップ後の Snapshot で、`tick_gap` が 2 以上のときの `tick_gap − 1` の総和。全ボットの合算なので、サーバーが 1 回飛ばすと接続数ぶん増える |
| Ping の送信・期限内の応答・未応答 | 計測全体の件数。`送信 = 期限内の応答 + 未応答`。期限後に届いた応答は未応答の内訳で、往復遅延の分布には入る |
| 判定 | 全ボットが接続に成功し、途中切断が 0 体で、全員がそれぞれ Snapshot を 1 件以上受け取ったときだけ `成功`（終了コード 0）。それ以外は `失敗`（終了コード 1）。受信間隔や往復遅延の値は判定に使わない |

往復遅延の送信時刻は送信処理の前に読むので、送信待ちの時間も含む。返らなかった Ping は分布に入らないので、未応答の件数と合わせて読む。

要約の時間集計は記録時刻が `--warmup-secs` 経過後の行を対象にする。百分位は最近傍順位法で、昇順の `ceil(p × n / 100)` 番目（`p` は百分率）。Snapshot 期待件数は `名目の --tick-hz × 対象秒数 × 接続成功数`。ウォームアップ後の対象秒数は `max(0, duration-secs − warmup-secs)`。

全員の準備後に決めた共通の開始時刻以降の Snapshot を集計する。開始通知の受け取りと重なった Snapshot はボット側の受信時刻で区別し、開始前のものだけを除外する。

最長の受信間隔と停止の回数は、開始から最初の受信までと、最後の受信から終了までの無音も含む。受信間隔の分布は計測中の連続する Snapshot の間隔だけで集計する。

`gap_at_start` と `gap_at_end` は、区間の終点がウォームアップ終了時刻以降なら区間全体を集計し、終点がそれより前なら除く。

出典は [record.rs](../bot/src/record.rs)、[stats.rs](../bot/src/stats.rs)、[session.rs](../bot/src/session.rs)。

### 50 ms を超えた区間の調べ方

ボットが受信した時刻の差が 50 ms を超えた区間を、ボットごとに次の順で分類する。例えば8人が同じ回に遅れた場合は8件。配信設定が 30 Hz でも 60 Hz でも同じ基準で、`--stall-ms` や終了コードには影響しない。

| 内訳 | CSV での確認方法 |
|---|---|
| 欠番あり | `tick_gap` が 2 以上で 2³¹ 未満。連続して3個抜けた場合も1区間と数える。タイマーが予定を飛ばした分も含む |
| 連番でサーバー時刻差も超過 | `tick_gap` が 1 で、同じボットが前回受け取った Snapshot との `server_time_ms` の差が 50 ms を超える |
| 連番で時刻差は基準内 | 同じく連番で、サーバー時刻差が 0〜50 ms |
| 比較不能 | ティックの重複・逆行、連番でサーバー時刻が逆行、または比較に必要な値がない |

区間の終点でウォームアップを判定する。直前の Snapshot がウォームアップ中でも差の計算に使う。サーバー時刻同士、受信時刻同士で差を取るため、時計の原点を揃える必要はない。受信間隔は丸める前の値で判定し、ちょうど 50 ms は含めない。CSV は小数第3位までのため、境界では表示値が一致しても集計が変わることがある。

欠番が多ければ、同じ番号が他の参加者に届いたかを確認する。連番でサーバー時刻差も大きければ、試合の処理やタイマーを調べる。時刻差が基準内なら、中継、回線、受信側の処理待ちも調べる。時刻差だけで原因や片道の遅延は特定できない。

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
| [#3](https://github.com/otomatty/edge-strike/issues/3) | 30 / 60 Hz × `interval` / `timeout`。各 600 秒 | 下の #3 | 受信間隔の中央値・p99・最大、飛んだティック数の合計（`timeout`） |
| [#4](https://github.com/otomatty/edge-strike/issues/4) | 東京の家庭用回線とモバイル回線で、それぞれ `--hint apac-ne` あり・なしを比較。各 600 秒、Ping 10 Hz | 下の #4 | 往復遅延の中央値・p99、Ping の未応答の件数 |
| [#5](https://github.com/otomatty/edge-strike/issues/5) | 2 / 4 / 8 / 12 / 16 人 × Input 30 / 60 Hz（配信 30 Hz） | 下の #5 | #3 の指標、ボットごとの最悪値 2 つ、終了コード、途中切断数、CSV の `error` / `closed` の `detail` に `overloaded` が出るか |
| [#6](https://github.com/otomatty/edge-strike/issues/6) | 8 人、片道 20 ms、損失 0 / 1 / 3 / 5%、各 60 秒を 3 回 | [ローカル専用ツール](packet-loss.md) | 最長の受信間隔、200 ms 超の停止回数、影響を受けた人数 |
| [#7](https://github.com/otomatty/edge-strike/issues/7) | 8 人で `rays` 0 / 200 / 1000 / 4096 × `rewind` 0 / 6 | 下の #7 | 受信間隔の伸び、飛んだティック数の合計、ダッシュボードの CPU 時間 |
| [#8](https://github.com/otomatty/edge-strike/issues/8) | 8 体、600 秒を 1 回 | `bench cost --players 8 --duration-secs 600 --estimate-cost` | ボットの観測値とダッシュボードのリクエスト数・duration |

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
bench tokyo-default --duration-secs 600 --ping-hz 10
bench tokyo-apac-ne --hint apac-ne --duration-secs 600 --ping-hz 10
curl -i "https://${MATCH_URL#wss://}/room/tokyo-apac-ne-${run_id}/info"
```

既定（2 体、Ping 2 Hz、30 秒）のままだと往復遅延の標本は約 116 件で、p99 は上から 2 番目の 1 件で決まる。600 秒・10 Hz にすると、2 体で約 12,000 件になる。

#4 は指定あり・なしで別々の未使用の部屋名を使い、ボットを先に接続する。`/info` も DO を取得するため、確認は接続後に行う。`apac-ne` は北東アジア太平洋で、`apac-se` とともに `apac` より細かい指定。hint は指定地域からの遅延が小さくなるように配置先を選ぶ目安で、指定地への配置は保証されない。指定なしなら最初のリクエストに近い場所に作られる。`x-entry-colo` は入口 Worker の拠点を示す。DO の拠点を直接返す実装はなく、ダッシュボードでの確認は未確認。 [G](#出典)

```bash
# #5
for players in 2 4 8 12 16; do
  for hz in 30 60; do
    bench "players-${players}-${hz}" --players "$players" --tick-hz 30 --input-hz "$hz"
  done
done
```

#6 は [パケット損失試験](packet-loss.md) を参照。外部回線を変更せず、ローカルのボットとサーバーの間に Linux ゲストの TCP 接続を置く。4 条件の各回で、設定した損失率に加えて実際の破棄数と、開始直後・終了直前も含む停止時間を記録する。

```bash
# #7
for rays in 0 200 1000 4096; do
  for rewind in 0 6; do
    bench "cpu-${rays}-${rewind}" --players 8 --rays "$rays" --rewind "$rewind"
  done
done
```

`rays` は毎ティック [hitscan](../shared/src/hit.rs) を追加実行する。本番の DO 自身の時計では CPU 時間を測れない。ローカルの `wrangler dev` では時計が進むので CPU プロファイルを取れる。メモリ使用量を測る実装はなく、ダッシュボードでの確認は未確認。 [room.rs](../server-do/src/room.rs)、[D](#出典)

`rewind` が 1 以上のときは、ラグ補償の処理を模す。射撃 1 発ごと・負荷用レイ 1 本ごとに、標的全員について位置履歴の 2 ティック（`rewind` ティック前と `rewind − 1` ティック前）を引き、その間を補間した位置で判定する。補間の位置は射手の ID かレイの通し番号から決まる固定値で、乱数は使わない。`rewind` が 0 のときは履歴を記録も参照もせず、標的の配列をティックに 1 回だけ作る。模していないものは次のとおり。巻き戻し量は部屋で共通の固定値で、射手ごとの遅延からは決めない。発砲時刻の検証、射手の位置の巻き戻し、姿勢や当たり判定の形の巻き戻しはしない。 [room.rs](../server-do/src/room.rs)

履歴の参照は深さによらず同じ手間なので、`rewind` は 0 と 6 の 2 通りにした。ホスト上で `Room::step` を直接回す計測（`cargo test -p edge-server-do --release -- --ignored --nocapture step_cost`、8 人、2,000 ティック）を 3 回行うと、`rays=4096` の 1 ティックは 3.5〜4.8 ms で、`rewind` 6・12 は `rewind=0` の 0.92〜1.09 倍だった（2026-12-11、Windows のネイティブ。WASM の数値ではない）。このネイティブの結果だけでは WASM での差を判断できない。

通信を介さずに比較する場合は [WASM の試合処理の反復計測](room-profile.md) を使う。同じ入力で巻き戻しの有無を交互に測り、1 組ごとの差と線形メモリの確保量を記録する。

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
bench tokyo-default --duration-secs 600 --ping-hz 10
bench tokyo-apac-ne --hint apac-ne --duration-secs 600 --ping-hz 10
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
  foreach ($rewind in 0, 6) {
    bench "cpu-$rays-$rewind" --players 8 --rays $rays --rewind $rewind
  }
}
```

```powershell
# #8
bench cost --players 8 --duration-secs 600 --estimate-cost
```

#6 の[再現ツール](packet-loss.md)は Linux x86-64 を対象にしている。Windows 側の TCP 実装や実回線での挙動は別途確認する。

### #8 の試算

| 項目 | 式・単価 |
|---|---|
| ボットの DO リクエスト見積もり | `接続成功数 + (送信 Hello + Input + Ping) / 20` |
| 1 試合の推定 duration | `(計測終了 − 最初の Welcome 受信) [秒] × 0.128 GB` |
| DO リクエスト超過分 | `ceil(max(0, 月間の課金換算リクエスト数 − 1,000,000) / 1,000,000) × $0.15` |
| DO duration 超過分 | `ceil(max(0, 月間 duration [GB-s] − 400,000) / 1,000,000) × $12.50` |

アカウントがこの試合だけで Workers Paid を使う場合を仮定する。各項目をひと月分合算し、込み枠を 1 回引いてから、残った使用量をそれぞれ 100 万単位で切り上げる。基本料は月 $5 を 1 回だけ加える。既に契約済みなら、他の利用が消費する枠も含めて超過分の差を計算する。入口の Worker、ストレージ、税、その他サービスの費用は含まない。 [E](#出典)、[cost.rs](../bot/src/cost.rs)

WebSocket 接続作成は 1 件、DO の受信メッセージは 20 件を課金上の 1 件とし、DO からの送信は無料。ボットの Ping はアプリのメッセージなので換算に含める。WebSocket の制御フレームの Ping は無料。送信完了を受信の近似に使う。接続失敗・途中切断・Snapshot が全体で 0 件の計測では月額を出さない。

全員が 1 つの部屋で共通の終了時刻まで遊ぶ。最初の Welcome から最後の退出予定時刻までには全員の準備待ちとウォームアップを含み、人数分を足さない。DO の課金時間には接続準備、退出処理、休止までの時間などの差があり得る。実際の請求を照合する際は、対象期間・部屋以外の利用と `/info` などの HTTP リクエストを区別し、ダッシュボードの WebSocket 受信メッセージ数だけに 20:1 を適用する。duration はダッシュボードの GB-s を使う。

#### サーバーで受信数を照合する

最後の退出で `/info` の値はリセットされる。検証時は `usage-log` 機能を指定すると、リセットの前にサーバーが `room_usage` を 1 行出す。通常のビルドでは無効。ローカルでの例を示す。生成先の `build/` に手動ビルド用の設定の写しを作り、Wrangler の自動ビルドで上書きされるのを防ぐ。

```bash
cd server-do
worker-build --release . -- --features usage-log
sed '/^\[build\]$/,/^$/d; s|^main = "build/|main = "|' wrangler.toml > build/wrangler-usage.toml
npx wrangler dev --local --config build/wrangler-usage.toml --port 8787
```

別のターミナルでリポジトリのルートから次を実行する。ログに部屋名や参加者の識別子を含めないため、他の部屋と同時に計測しない。

```bash
cargo run --locked -p edge-bot -- --room cost-8 --players 8 --duration-secs 600 --tick-hz 30 --input-hz 60 --ping-hz 2 --estimate-cost --out out/cost-8.csv
```

`active_ms` は最初の参加確定から最後の退出まで。`connections` は新規参加数、`messages` は参加が確定した `Hello` と参加中の WebSocket 受信イベントの合計、`inputs` はそのうちの入力数。ボットの送信数とサーバーの受信数が一致するか確かめる。復元前の件数は記録に含められないので、`restored` が正なら再計測する。

#### 8人・10分の試算（2026-12-13）

参加前の `Hello` 確認を必須にする前の計測。Linux、Wrangler 4.173.1 のローカル実行、worker-build 0.9.0 で最適化した WASM、`interval` 30 Hz、入力 60 Hz、Ping 2 Hz、600 秒。1 部屋につき 8 体が接続し、2 回とも途中切断 0、Ping 未応答 0。1 回目は通常のビルド、2 回目は `usage-log` を有効にした。端末上で別のビルドやゲームの起動確認も行ったため、この 2 回から配信の安定性やログの負荷は比較しない。

| 条件 | Input / Ping / Hello | 秒 | 課金換算リクエスト | 推定 GB-s | 月 1,000 試合 | 月 10,000 試合 |
|---|---:|---:|---:|---:|---:|---:|
| 1 回目、ボットの観測 | 284,904 / 9,584 / 8 | 600.327 | 14,732.8 | 76.842 | $7.10 | $39.55 |
| 2 回目、サーバーで照合 | 283,524 / 9,584 / 8 | 600.361 | 14,663.8 | 76.846 | $7.10 | $39.40 |
| 参考、設定値どおり送信し準備時間を除く | 288,000 / 9,600 / 8 | 600 | 14,888.4 | 76.800 | $7.10 | $39.70 |

2 回目のサーバーログは `room_usage active_ms=600361 connections=8 restored=0 messages=293116 inputs=283524`。受信 293,116 件は送信 3 種の合計と一致した。ボットから観測した時間は 600.342 秒で、サーバーとの差は 19 ms。実効入力頻度は 1 人あたり 1 回目が 59.36 Hz、2 回目が 59.07 Hz だった。

月額は基本料 $5 込み。例えば 2 回目を月 10,000 試合に換算すると、リクエスト超過 $21.90 と稼働時間超過 $12.50 を加えて $39.40 になる。ローカルで実測した件数と時間からの推定で、Cloudflare の本番メトリクスや請求額との照合は未実施。デスクトップのオフライン試合にはこの通信は発生しない。

## 9. #9 の仮の合格ラインとの対応

[本番とローカルの結果を条件ごとに整理したレビュー](network-review.md) で、観測できた範囲と未達の条件を確認できる。

| 合格ライン | 対応する要約の値 |
|---|---|
| 30 Hz 配信で受信間隔の p99 が 50 ms 以内 | #3 の「受信間隔」p99 と「ボットごとの受信間隔 p99 の最悪値」。p99 だけなら 25 Hz の等間隔（40 ms）でも満たせるので、「Snapshot 受信率」と「ボットごとの Snapshot 受信率の最悪値」が名目に近いことも見る。終了コード 0 |
| 東京からの往復遅延が中央値 50 ms 以内・p99 120 ms 以内 | #4 の「往復遅延」中央値・p99 と、Ping の未応答の件数（未応答は分布に入らない） |
| 8 人・30 Hz で余裕を持って動く | #5 の終了コード 0（全ボットが接続し、途中切断なし）、受信間隔の中央値・p99・最大、ボットごとの最悪値 2 つ、Snapshot 受信率。「余裕」の数値基準は未確認 |
| 損失 3% で受信停止が 200 ms を超えない | #6 の「最長の受信間隔」が 200 ms 以下、「200 ms を超えた停止」が 0 回、終了コード 0。損失を両方向にかけた手順で測る |

終了コードは、全ボットの接続、途中切断の有無、Snapshot を 1 件以上受け取ったかどうかだけで決まる。受信間隔や往復遅延のしきい値は入っていないので、数値の合否は要約を読んで決める。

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

### 修正後の確認

2026-12-11、上と同じ Windows の環境、`X_LOCAL_OBSERVABILITY=false`。ボットの判定・Ping の台帳、サーバーの `rewind` とティック番号を直した後の確認。この節より上の表は、修正前のコードでの値。

- 2 体・30Hz・`timer=interval`・10 秒。終了コード 0。受信率 83.33%、ボットごとの受信間隔 p99 の最悪値 49.04、ボットごとの受信率の最悪値 83.33%。Ping は送信 36 件、期限内の応答 36 件、未応答 0 件。
- 8 体・60Hz・`timer=timeout`・`rays=500`・`rewind=6`・10 秒。終了コード 0。受信間隔は 16.25 / 30.48 / 32.28 / 34.77、受信率 96.48%。飛んだティック数の合計は 144（8 体の合算。1 体あたり 18）で、受信できなかった分とほぼ一致する。実行中の `/info` は `ticks_skipped` を含む 10 項目を返した。
- 存在しないポートに向けると、接続失敗 2 体で終了コード 1。
- 3 体のうち 1 体を TCP の中継で 4 秒後に切ると、途中切断 1 体で終了コード 1。ボットごとの受信率の最悪値は切れたボットの 36.19% だった。
- 16 人で満員の部屋に 2 体を足すと、503 で接続失敗 2 体、終了コード 1。
- `--ping-timeout-ms 1` では、送信 100 件、期限内の応答 4 件、未応答 96 件（すべて期限後に届いた）で、終了コードは 0。CSV には `ping_timeout` が 96 行、`detail` が `late` の `pong` が 96 行残った。
- 8 体・60Hz・`timer=timeout`・`rays=4096` で `rewind` 0 / 6 / 12 を各 8 秒。受信率は 80〜88% で、`rewind` による差は実行ごとのばらつきに埋もれた（§8 のホスト上の計測と同じ結論）。

## 11. 本番で確認したことと残る検証

2026-12-11 の Windows 端末からの本番計測で、WebSocket 接続、10 分間の連続受信、入口 Worker の拠点、タイマー 2 方式の受信間隔、8 人・16 人の接続と CPU 時間を記録済み。条件別の数値と解釈は [通信経路の計測レビュー](network-review.md) を参照。検証キットと対戦クライアントでは処理内容が異なる。

- 有線・モバイルでの再計測。休止からの復元、実際の DO の拠点、`overloaded` の発生条件、メモリ使用量と課金の実測。
- 1 DO あたり毎秒 1,000 件は負荷に依存する目安。128 MB は JavaScript と WASM を含む isolate 単位の上限。どちらも 1 試合が使える量を保証しない。 [F](#出典)
- 地域指定は最初の取得だけに作用する。利用可能な値と制約は [G](#出典) を参照。
- Windows での #6（損失 3%・遅延 20 ms）の再現方法。§4 と §8 の PowerShell 版のうち、デプロイと本番に向けた実行。
- ローカルの `wrangler dev` では、426 の応答に `Upgrade: websocket` ヘッダーが付かなかった（[lib.rs](../server-do/src/lib.rs) では付けている）。本番で付くかは未確認。
- Windows のボットで、入力の送信間隔がタイマーの刻みの影響を受けていないか（送信件数は名目どおりだった）。
- #6 について、本番への経路に実際の損失があった場合の停止時間。
- #7 の本番計測は各条件 1 回で、WASM 上での `rewind` の負荷の差を切り分けるには [同じ条件での反復](https://github.com/otomatty/edge-strike/issues/7#issuecomment-7613851515) が必要。
- 本番で `timer=timeout` が予定を飛ばす頻度。

## 12. 出典

<a id="出典"></a>

初回確認日 2026-12-10。H は 2026-12-11。E・F と G の配置に関する公式資料は 2026-12-13 に再確認。issue の計測条件とローカル結果は依頼時の記録による。

| 参照 | URL |
|---|---|
| A アラーム | [Alarms](https://developers.cloudflare.com/durable-objects/api/alarms/)、[Rules of Durable Objects](https://developers.cloudflare.com/durable-objects/best-practices/rules-of-durable-objects/)、[旧 KV ストレージ API](https://developers.cloudflare.com/durable-objects/api/legacy-kv-storage-api/) |
| B 休止 | [Durable Object lifecycle](https://developers.cloudflare.com/durable-objects/concepts/durable-object-lifecycle/)、[Use WebSockets](https://developers.cloudflare.com/durable-objects/best-practices/websockets/) |
| D 時計 | [Performance](https://developers.cloudflare.com/workers/runtime-apis/performance/)、[Security model](https://developers.cloudflare.com/workers/reference/security-model/) |
| E 料金 | [Durable Objects pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/)、[公式の単価・切り上げ規則](https://github.com/cloudflare/cloudflare-docs/blob/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/partials/durable-objects/durable-objects-pricing.mdx)、[公式の計算例](https://github.com/cloudflare/cloudflare-docs/blob/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/durable-objects/platform/pricing.mdx)（2026-12-13 確認） |
| F 制限 | [DO の処理量](https://github.com/cloudflare/cloudflare-docs/blob/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/durable-objects/best-practices/rules-of-durable-objects.mdx#L201-L203)、[isolate のメモリ](https://github.com/cloudflare/cloudflare-docs/blob/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/workers/platform/limits.mdx#L129-L132) |
| G 配置 | [Data location](https://developers.cloudflare.com/durable-objects/reference/data-location/)、[新しい Asia-Pacific location hints](https://developers.cloudflare.com/changelog/post/2026-06-19-apac-ne-apac-se-location-hints/) |
| H tc | [tc(8)](https://man7.org/linux/man-pages/man8/tc.8.html)、[tc-netem(8)](https://man7.org/linux/man-pages/man8/tc-netem.8.html)、[tc-mirred(8)](https://man7.org/linux/man-pages/man8/tc-mirred.8.html) |
| workers-rs | [workers-rs](https://github.com/cloudflare/workers-rs)（手元の `worker-0.9.0` と `worker-macros-0.9.0` を確認） |
| 計測条件 | [issue #2](https://github.com/otomatty/edge-strike/issues/2)、[issue #9](https://github.com/otomatty/edge-strike/issues/9)、[issue #6](https://github.com/otomatty/edge-strike/issues/6)、[issue #7](https://github.com/otomatty/edge-strike/issues/7) |
