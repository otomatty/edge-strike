# 案 B の1試合あたりの通信量と費用

[#8](https://github.com/otomatty/edge-strike/issues/8) の試算を [#9 の案 B](realtime.md) に広げた。ゲームで扱うデータ量から Realtime の費用を予測する。実際の請求額を確かめるには、同じ期間の SFU と TURN の利用量を管理画面で照合する必要がある。

## 手順

[ローカルの試合サーバーと中継](realtime.md#実行と検証) を起動し、リポジトリのルートで実行する。試合サーバーでも受信数と時間を照合する場合は [usage-log](measurement.md#サーバーで受信数を照合する) を有効にする。

```sh
cargo run --locked --release -p edge-bot -- --transport realtime \
  --players 8 --tick-hz 30 --input-hz 60 --duration-secs 600 \
  --room price-8 --estimate-cost --out out/realtime-price.csv
```

- 計測用 v0 の試合を使う。デスクトップの1対1は v1 で、人数、メッセージの長さ、更新頻度、試合時間が違う。
- `--estimate-cost` は全員が完走し、全員が状態更新を受け取った場合だけ月額を表示する。DO と Realtime は別々に表示する。従来の WebSocket 直結では DO のみ。
- DO は[従来の計算式](measurement.md#8-の試算)を使う。接続と受信メッセージは別に数え、試合中の稼働時間は部屋単位で扱う。試合サーバーに届かなかったメッセージも送信数には入る。
- Realtime では SFU から各参加者への状態更新と Pong、中継へ返す入力と Ping が送出分。ボットの受信量から Welcome（接続ごとに7 B）、送信量から Hello（同3 B）を引き、両方向を1回ずつ合計する。どちらの制御メッセージも SFU を通らない。SFU に入力した分の料金はかからない。
- 同じ使用量を月間の試合数分足してから、SFU と TURN で共有する残りの無料枠を1回だけ引く。1 GB を10億 B として、超過分に $0.05/GB を掛ける。無料枠が1,000 GB 残っている場合と、別の用途で既に使い切った場合の両方を表示する。
- WebRTC のヘッダー、暗号化や接続確立、確認応答、経路上の損失、実際の契約での端数処理は見積もりに含まない。送信した入力が未達なら中継向けを過大に、SFU が送った状態が未達なら参加者向けを過小に見積もり得る。中継を動かす計算資源とネットワーク、入口の Worker、ストレージ、税も別途必要になる。

## 出典

2026年12月14日確認。[Realtime SFU と TURN の料金](https://developers.cloudflare.com/realtime/sfu/platform/pricing/)（[確認時の原文](https://github.com/cloudflare/cloudflare-docs/blob/6f42a909b2589270219f522a7a7ee74b746b719d/src/content/docs/realtime/sfu/platform/pricing.mdx)）、[Durable Objects の料金](https://developers.cloudflare.com/durable-objects/platform/pricing/)、[Workers の料金](https://developers.cloudflare.com/workers/platform/pricing/)。
