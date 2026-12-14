# 案 B の通信経路

[Issue #9](https://github.com/otomatty/edge-strike/issues/9) で採用した構成を検証する。試合を進めるのは、これまでと同じ Durable Object（以下 DO）の `MatchRoom`。試合の配信形式を共用し、既存の WebSocket 直結と比較できる。

```text
デスクトップの端点 ── WebSocket（接続の交渉、Hello / Welcome、終了）──┐
       │                                                           │
       └── DataChannel ── Realtime SFU ── DataChannel ── edge-relay ─┘
                                                          │
                                                  WebSocket（既存）
                                                          │
                                                Worker → MatchRoom
```

## 役割

- [edge-realtime](../realtime/src/lib.rs) は Rust のネイティブ端点。シグナリング用 WebSocket の接続先は中継の `/room/{name}/ws`。UDP を使えない場合はエラーを返し、別の経路に切り替えない。
- [edge-relay](../realtime/relay/src/main.rs) は WebRTC を受け取り、**参加者ごとに専用の WebSocket 1本**で DO へ転送する。中継が試合結果を決める処理はない。SFU の WebSocket アダプターは PCM 音声と JPEG 映像向けで、DataChannel は中継できない。公式のゲーム例でもネイティブ端点を使う。
- 制御用 WebSocket で接続を交渉し、チャンネルが開いたら既存のバージョンの `Hello` を検査して DO に接続する。最初の `Welcome` を制御経路で受け取ってから、`Input` と `Ping` を上り、`Snapshot` と `Pong` を下りの DataChannel へ流す。計測用 Ping はデータと同じ経路を往復する。重複や順序が逆転した入力は中継、古い位置情報は受信側で捨てる。連番の周回も扱う。
- 双方向の DataChannel は `ordered: false`、`maxRetransmits: 0`。公開・購読の各 API と端点で設定をそろえる。WebRTC の内部には混雑制御などの待ちがあり、DO 側の区間には TCP の再送待ちも残る。停止時間や利用料が改善するかは別途計測が必要。
- 中継からの状態更新と Pong、ローカルの SFU 代役での転送は、[送信バッファが満杯の場合](https://docs.rs/webrtc/0.21.4/webrtc/data_channel/trait.DataChannel.html#method.try_send)だけそのデータを破棄し、次の更新を待つ。切断や不正な長さはエラーにする。制御用 WebSocket はこの対象に含めない。送信元のボットは入力の送信を受け付けられなかった場合を引き続きエラーとして扱う。

## 実行と検証

リポジトリのルートから次を実行する。テストではループバックの UDP と TCP だけを使う。WebRTC の実装はローカルでも本物を使い、両端の接続・チャンネル交渉・古いパケットの除外・切断を確認する。Connection API の HTTP 試験では本番にアクセスせず、公開後に購読が失敗した場合も検査する。

```sh
cargo test --locked -p edge-realtime -p edge-relay
```

追加で、同じホストの模擬 Connection API に実際の SDP を渡して2本の接続を交渉し、双方向のデータと両セッションのチャンネル解放まで照合できる。試験用の API と SFU はループバックで待ち受ける。クライアントと中継は実際の SFU に接続するときと同じく、ローカルの IPv4 インターフェースを使うため、通常のテストからは外している。クラウドのアカウントや資格情報は不要。

```sh
cargo test --locked -p edge-relay --bin edge-relay -- --ignored --exact cloudflare::tests::negotiates_real_sdp_through_mock_api_and_routes_both_ways
```

[従来のサーバー起動手順](measurement.md#3-ローカルで動かす)で Wrangler をポート8787で起動し、別のターミナルで中継を起動する。

```sh
cargo run --locked --release -p edge-relay
```

中継は `127.0.0.1:8790` だけで待ち受ける。既定ではローカルに SFU の代役を置き、2本の独立した WebRTC 接続間で転送する。ID 3 と 4 を使い、両端の割り当てが異なる場合も検証する。DO への接続先は `--upstream` で固定する。検証用のローカル WS または WSS のルートだけを受け付ける。

## 同じボットで比べる

[ローカルでの比較結果](realtime-comparison.md) に8人で両経路を各3回計測した値をまとめた。[接続人数と入力頻度の試験](realtime-capacity.md) では、案 B で2〜16人の受信間隔と試合サーバーの受信件数を照合した。

サーバーと中継を上の手順で起動したまま、もう1つの端末から同じビルドのボットを使い、条件ごとに別の空の部屋へ接続する。

```sh
cargo run --locked --release -p edge-bot -- --players 8 --duration-secs 60 --room direct-01 --out out/direct-01.csv
cargo run --locked --release -p edge-bot -- --transport realtime --players 8 --duration-secs 60 --room realtime-01 --out out/realtime-01.csv
```

| オプション | 接続先の既定値 | 試合データ |
|---|---|---|
| `--transport websocket`（既定） | `ws://127.0.0.1:8787` | DO への WebSocket 直結 |
| `--transport realtime` | `ws://127.0.0.1:8790` | 中継を通る DataChannel |

`--url` でルートを変更できる。Realtime のときは中継の URL を使う。出力にはボット0が確認した経路を記録し、ローカルの代役と実際の SFU を区別する。CSV の形式は既存と共通で、ファイル名を経路ごとに分ける。

- `connected` は交渉開始から Welcome 受信まで。交渉とチャンネル準備を含み、試合中の通信遅延は `pong` で見る。
- 全員の接続と途中切断に加え、各ボットが計測中に少なくとも1回は Snapshot を受け取ったことを検査する。制御経路だけが開き、データを受け取れない参加者がいる場合は失敗する。ウォームアップを含めて判定し、成否と性能の合格基準は分ける。
- アプリのバイナリの送受信数に、シグナリングや WebRTC 内部のパケットは含まない。Realtime 経由の送信数は DO の受信数と一致しない場合がある。課金の比較は実際の SFU と中継を配置してから行う。

## Cloudflare Realtime を使う場合

ここからは SFU アプリを用意した後の確認手順。今回のローカル検証では実施していない。中継を起動するときに `--cloudflare-app` でアプリ ID を指定し、シークレット管理ツールから App Secret を標準入力に1行だけ渡す。引数・リポジトリ・クライアントへ秘密情報を含めない。実際の SFU を使うと外部への通信と利用料金が発生し得る。

1. [中継側の API 処理](../realtime/relay/src/cloudflare.rs) が接続ごとに新しい送信元・購読先の2セッションを作成する。各セッションで `datachannels/establish` の `server-events` に割り当てられた ID を予約し、SDP オファーに応答して `renegotiate` を完了する。アプリ用の ID は別途割り当てる。
2. 中継のセッションから `edge-state-v1` を公開し、対応する参加者だけがそのセッションの配信を購読する。`canReply` を有効にする購読者はそれぞれ1人だけ。参加者は SFU のセッション ID や購読先を選べない。購読側がチャンネルを開いたことを制御経路で通知してから参加を進める。
3. 切断・失敗時には、割り当てを確認できた両端のチャンネルを閉じ、PeerConnection を終了する。解放を確認できない場合はログに残す。タイムアウトした操作を無条件に繰り返さない。

## 検証できる範囲と制限

- 検証用の中継は同一マシンでの利用を想定する。実 SFU を選んでも、中継をプレイヤーと同じ PC に置いた測定では、プレイヤーからサーバー拠点までの回線の違いは比較できない。公開時は中継を信頼できるサーバー側へ配置し、制御経路の TLS、認証と参加許可、利用制限を用意する。アプリの資格情報を配布物に入れない。
- 現状は IPv4 の UDP 候補を使用し、TURN と再接続は未実装。各接続を試合ごとに新しく作る。先に参加したボットが他の参加者を待てるよう、最初の入力か Ping までは最大40秒待つ。以降は5秒間入力も Ping も来なければ参加を終了する。中継の同時接続は32件まで。
- 計測用の `Input` は短い操作を含めて欠落し得る。試合結果や確定が必要な操作には、別途サーバーの確認が必要。ボットの `--estimate-cost` で [SFU の通信量と費用](realtime-cost.md)も試算する。中継を動かす費用は別途見積もる。
- [目標値と以前の計測](https://github.com/otomatty/edge-strike/pull/48) と比べる際は、入力60 Hz、配信30 Hz、8人、同じ端末・回線で揃える。接続完了までの時間と、接続後の往復・受信間隔・欠落を分ける。

## 参照資料

2026-12-14 確認。Cloudflare 公式ドキュメントの [参照時点のソース](https://github.com/cloudflare/cloudflare-docs/tree/6f42a909b2589270219f522a7a7ee74b746b719d/src/content/docs/realtime/sfu) を使用した。

- [2つの端点の接続順序](https://developers.cloudflare.com/realtime/sfu/get-started/connection-patterns/#send-messages-between-two-endpoints)
- [DataChannel の配信条件と返信権限](https://developers.cloudflare.com/realtime/sfu/features/datachannels/)
- [Connection API](https://developers.cloudflare.com/realtime/sfu/api/) と [OpenAPI](https://developers.cloudflare.com/realtime/static/realtime-api-2024-05-21.yaml)
- [WebSocket アダプターの対象](https://developers.cloudflare.com/realtime/sfu/features/media-transport-adapters/websocket-adapter/) と [ゲーム用ネイティブ端点の例](https://developers.cloudflare.com/realtime/sfu/examples/cloud-gaming/)
- [webrtc-rs 0.21.4](https://docs.rs/webrtc/0.21.4/webrtc/)
