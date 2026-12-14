# 試合の通信経路の選択と計測レビュー

[構成の判断 #9](https://github.com/otomatty/edge-strike/issues/9) と [第二レビュー #13](https://github.com/otomatty/edge-strike/issues/13) の記録。DO は Cloudflare Durable Objects を指す。

## 2026年12月14日の決定

**案 B で開発を進める。** 試合サーバーの DO が勝敗を確定する。接続の交渉は WebSocket、参加者の入力・状態更新・Ping は Cloudflare Realtime SFU の WebRTC DataChannel を使う。[中継と DO の間](https://github.com/otomatty/edge-strike/pull/50) には WebSocket が残る。案 A の直結経路を比較用に維持する。

| 確認項目 | 案 B のローカル試験 | 判断 |
|---|---|---|
| 2人の試合 | [試合サーバー](https://github.com/otomatty/edge-strike/pull/53) と [クライアント](https://github.com/otomatty/edge-strike/pull/54) で復活と勝敗を照合。片道20 ms、損失0・1・3・5%の再試験で12試合とも一致 | ローカルの対戦は成立 |
| 8人・配信30 Hz | [人数別試験](https://github.com/otomatty/edge-strike/pull/57) の入力60 Hz では受信間隔 p99 が45.01〜48.76 ms。[各経路の比較](https://github.com/otomatty/edge-strike/pull/51) では案 B でも60.36 ms の回がある | 安定して50 ms 以下とはいえない |
| 8人・損失3% | [損失試験](https://github.com/otomatty/edge-strike/pull/52) で片道20 ms を加えた最初の3試合の最長は540.03 ms。200 ms 超の停止は参加者ごとに合算して10回 | 暫定目標を満たしていない |
| 月間費用 | [8人・10分の試算](https://github.com/otomatty/edge-strike/pull/56) で SFU 送出量はゲームデータから約38.39 MB。Workers Paid を試合だけで使う場合、月1万試合の基本料・DO・SFU の合計は SFU と TURN の共有枠の残量により $39.55〜$58.75 | 中継の運用と通信の付加分は別途見積もる |

ローカルでは SFU の代役を同じホストで動かした。実際の Realtime と DO を結んだ場合の東京からの RTT、過負荷の境界、実際の請求額は未確認。公開には中継の配置、TLS、認証と入室許可も必要になる。今回の選択で本番の接続先や公開設定は変更していない。

## 2026年12月13日に確認した案 A の結果

比較の基準は案 A（DO と WebSocket）。本番の検証キットでは 8 人の接続に成功したが、**30 Hz 配信時の受信間隔の p99 が暫定目標の 50 ms を超えた**。接続人数だけでは対戦の快適さや処理の余裕は判断できない。

| #9 の暫定条件 | 観測したこと | 判断 |
|---|---|---|
| 30 Hz、受信間隔 p99 が 50 ms 以下 | [#3](https://github.com/otomatty/edge-strike/issues/3#issuecomment-7613850056) の interval は 59.09 ms、timeout は 62.80 ms | どちらも未達 |
| RTT の中央値 50 ms 以下、p99 が 120 ms 以下 | [#4](https://github.com/otomatty/edge-strike/issues/4#issuecomment-7613850505) の地域指定なしでは 15.68 / 69.51 ms、北東アジア指定は 15.77 / 60.40 ms | この Wi-Fi 回線では達成。家庭用とモバイルを分けた比較は未実施 |
| 8 人・30 Hz で余裕がある | [#5](https://github.com/otomatty/edge-strike/issues/5#issuecomment-7613850976) で入力 60 Hz の 8 人は全員接続、途中切断 0。受信間隔 p99 は 66.92 ms | 30 秒の実行は成功。長時間の余裕は未判定 |
| 損失 3% で 200 ms 超の停止が 0 回 | [隔離した Linux での計測 #46](https://github.com/otomatty/edge-strike/pull/46) では 8 人、60 秒 × 3 回で各試合延べ 248 / 3 / 23 回。最長 870.6 / 289.9 / 434.0 ms | ローカルの 3 試合すべてで未達。本番の頻度は未判定 |

表の最初の 3 行は 2026-12-11 に Windows 11 の Wi-Fi 端末から本番の検証キットで測定した記録に基づく。後日のローカル計測と条件が異なる。現在のオフライン対戦のフレームレートや対戦ルールの評価には使えない。

## 数字の読み方

- **送出と受信**　[#3 のボット 0](https://github.com/otomatty/edge-strike/issues/3#issuecomment-7613850056) が記録した 30 Hz のサーバー時刻差は 33〜34 ms。timeout 方式での受信間隔は、2 人合計で 5 回、200 ms を超えた。時刻は[配信処理の呼び出し直前](../server-do/src/lib.rs)のもの。そこから先の処理、ネットワーク、受信側の待ち時間を分けて測っていない。Wi-Fi だけを原因にできない。interval の受信率 101.01% は 33 ms 刻みで説明できる。60 Hz にすると配信間隔の基準そのものが変わる。
- **地域**　[#4](https://github.com/otomatty/edge-strike/issues/4#issuecomment-7613850505) の NRT は入口の Worker の拠点。配置のヒントは DO の所在地を保証しない。初回の取得時にだけヒントが考慮されるので、別の部屋名で比較する。2 条件各 1 回の p99 の差だけで指定を固定しない。
- **人数と負荷**　[#5](https://github.com/otomatty/edge-strike/issues/5#issuecomment-7613850976) の 16 人は 29,711 件 / 30 秒で約 990 件/秒。公表の目安 1,000 件/秒に近い。8 人・入力 60 Hz、アプリの Ping が 2 Hz なら定常時に毎秒約 496 メッセージ。入退室時の負荷は別に加わる。課金の 20:1 換算は処理能力には適用しない。
- **CPU とメモリ**　[#7](https://github.com/otomatty/edge-strike/issues/7#issuecomment-7613851515) の最大負荷条件は 30 秒間に CPU 4,577 ms、約 900 ティックで割ると 5.1 ms。部屋全体の合計から計算した平均で、個別のティックの最悪値や判定関数単体の所要時間は分からない。巻き戻しなしで 200 本の方が 1,000 本より重く、各 1 回では増加分を推定しにくい。[同じ入力で反復した単独の WASM 計測 #47](https://github.com/otomatty/edge-strike/pull/47) では、4,096 本で巻き戻しによる増分の中央値は 1 ティックあたり 0.156 / 0.185 ms。線形メモリの確保量は準備後 1,179,648 バイトで変わらなかった。128 MB は JavaScript と WASM を合わせた実行環境（isolate）の上限。実際の DO の使用量は未計測。
- **費用**　[8 人・10 分の試算 #44](https://github.com/otomatty/edge-strike/pull/44) では、サーバーで 293,116 メッセージ、部屋の稼働は 600.361 秒、課金換算のリクエストは約 14,664 件。2 回のローカル観測では Workers Paid の基本料 $5 を含めて月 1,000 試合で $7.10、10,000 試合で $39.40〜39.55。アカウントに他の利用がない前提で、入口 Worker、ストレージ、税を含めない。試合中のタイマーは休止を妨げる。本番の稼働時間と請求額は Cloudflare の集計が必要。
- **損失**　受信側で片道 20 ms の遅延を加えた仮想回線では、損失 0% でも 200 ms 超が 44 / 9 / 8 回あった。3% の初回で受信が止まった 248 回のうち、サーバー側も配信直前の時刻差が 200 ms を超えたのは 10 回。中継やゲストの実行待ちも影響し得る。回線別の再計測には、[開始通知と重なった受信の修正 #45](https://github.com/otomatty/edge-strike/pull/45) を含める。

## 次の比較で確かめること

1. 同じ端末・同じビルドで、8 人・30 Hz・入力 60 Hz の条件を固定する。有線と Wi-Fi で複数回測り、モバイル回線の RTT も別に記録する。各回は新しい部屋を使う。
2. ボットごとに受信間隔の p99、最大、200 ms 超の回数、Snapshot 受信率、Ping の未応答、途中切断を残す。一部の端末に集中する遅れも確認する。CPU は複数回の分布で比較する。
3. [終了時の入力の修正](https://github.com/otomatty/edge-strike/pull/58) も含むボットで、実際の SFU と中継を使った案 B を案 A と同じ条件で測る。入口や試合の拠点、片道の追加遅延、参加者側での回線損失の条件を記録する。受信側で停止が発生した場合は、前後のティックと配信時刻の差を照合する。

## 参照した仕様

2026-12-13 確認。各計測値の出典は表と本文のリンクを参照。

- [Cloudflare の DO の負荷設計指針](https://github.com/cloudflare/cloudflare-docs/blob/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/durable-objects/best-practices/rules-of-durable-objects.mdx#L201-L203)（毎秒 1,000 件は目安であり、処理内容に依存する）
- [Workers のメモリ上限](https://github.com/cloudflare/cloudflare-docs/blob/fdfea8bce2d2279c4429b97e8927fe03c7201000/src/content/docs/workers/platform/limits.mdx#L129-L132)
- [DO の配置](https://developers.cloudflare.com/durable-objects/reference/data-location/)、[WebSocket と休止](https://developers.cloudflare.com/durable-objects/best-practices/websockets/)、[DO の料金](https://developers.cloudflare.com/durable-objects/platform/pricing/)
