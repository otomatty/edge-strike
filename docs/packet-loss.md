# WebSocket のパケット損失試験

[課題 #6](https://github.com/otomatty/edge-strike/issues/6) のため、8 人が 30 Hz の配信を受けるときに、200 ms を超えて更新が止まる頻度と長さを調べた。判定基準は [#9 の暫定値](https://github.com/otomatty/edge-strike/issues/9)。計測日 2026-12-13。

**損失 3% の 3 試合すべてで、200 ms を超える停止があった。** 8 人分を合計すると各試合 248 回、3 回、23 回、最長は順に 870.6 ms、289.9 ms、434.0 ms。損失 0% でも 44 回、9 回、8 回の停止を観測した。全 12 試合で 8 人が最後まで接続した。試験結果から本番の停止頻度を推定したり、原因を TCP の再送だけに絞ったりはできない。

## 各試合の結果

| 損失設定 | シード | 実測損失 | p99 | 最長 | 停止回数 | 人数 | 同時 | サーバー最大 | 双方で停止 |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0% | 701 | 0.000% | 166.3 | 319.5 | 44 | 8 | 8 | 46 | 0 |
| 0% | 702 | 0.000% | 68.0 | 386.1 | 9 | 8 | 8 | 40 | 0 |
| 0% | 703 | 0.000% | 73.8 | 272.6 | 8 | 8 | 8 | 36 | 0 |
| 1% | 701 | 1.035% | 119.8 | 303.1 | 3 | 3 | 2 | 40 | 0 |
| 1% | 702 | 0.988% | 104.5 | 207.9 | 1 | 1 | 1 | 34 | 0 |
| 1% | 703 | 1.015% | 111.0 | 356.5 | 8 | 6 | 4 | 89 | 0 |
| 3% | 701 | 3.115% | 266.1 | 870.6 | 248 | 8 | 8 | 213 | 10 |
| 3% | 702 | 3.018% | 111.5 | 289.9 | 3 | 3 | 1 | 34 | 0 |
| 3% | 703 | 2.911% | 112.5 | 434.0 | 23 | 8 | 6 | 200 | 0 |
| 5% | 701 | 5.143% | 129.7 | 435.2 | 26 | 7 | 3 | 161 | 0 |
| 5% | 702 | 4.969% | 136.8 | 413.0 | 29 | 8 | 8 | 49 | 0 |
| 5% | 703 | 5.051% | 122.3 | 976.9 | 13 | 8 | 1 | 36 | 0 |

- 時間は ms。p99 は全員の連続する Snapshot の受信間隔を昇順に並べ、件数の 99% を切り上げた順位の値。最長と停止回数には、計測開始から初回まで、最後の受信から計測終了までの間隔も含めた。損失 5%・シード 701 では、最後の受信から終了までの停止 3 回（205.1〜206.4 ms）も数えた。これらには比較できる 2 件目のサーバー時刻がないため、サーバー時刻の集計からは除外した。ほかの試合では両端とも 200 ms 以内だった。
- 停止回数は 200 ms を超えた回数の延べ数。8 人が同じ瞬間に止まれば 8 回と数える。人数は 1 回以上止まったボット数、同時はそれぞれの停止区間が重なった最大人数。
- 「サーバー最大」は、受信が止まった区間の前後 2 件で [配信処理直前のサーバー時刻](../server-do/src/lib.rs) の差を取り、その最大値を示す。「双方で停止」はその差も 200 ms を超えた回数。端末とサーバーの時計同士は比較しない。
- 3% の初回では受信側の停止 248 回のうち、サーバー時刻の差も 200 ms を超えたのは 10 回だった。ほかの 238 回にも、配信処理、中継、ゲスト、受信側の実行待ちが含まれ得る。3% の各試合で実際に送れた入力は 1 人あたり 52.23 / 59.53 / 59.26 Hz、名目 30 Hz に対する Snapshot の受信率は 77.00 / 96.80 / 96.28% だった。各回のばらつきが大きいため、特定の試合を外さずに掲載した。
- 2 巡目以降の 8 試合ではホストの `vmstat` の `st` も 1 秒ごとに採取した。ゲストの最終カウンターを記録する直前 60 秒の平均は試合によって 5.0〜8.8% だった。これは仮想 CPU が割り当てを待っていた時間の割合で、特定の受信停止を直接説明する値ではない。初回の 3% 条件ではこの記録がない。

## 実行方法

Linux x86-64 で、Python 3.11 以降、Rust 2024、静的リンク用の libc、GNU cpio、静的リンク済みの BusyBox、iproute2 の `tc`（netem の seed 対応）、`ldd`、`qemu-system-x86_64` を使う。KVM は不要。起動するカーネルと 5 つのモジュール（`ifb`、`sch_ingress`、`cls_matchall`、`act_mirred`、`sch_netem`）は同じビルドのものを用意する。カーネルは devtmpfs、virtio PCI、virtio console と 8250 シリアルコンソールが組み込みで必要。モジュールが zstd 圧縮なら `zstd` も必要になる。

1. [ローカル起動手順](measurement.md#3-ローカルで動かす) に従い、`server-do` で `npx wrangler dev --local --port 8787` を起動する。初回ビルドを終えてから次に進む。他の計測やビルドは同時に行わない。
2. 別の端末を開き、リポジトリのルートで以下を実行する。例では Debian の署名済みパッケージ配布元から入手したカーネルを一時ディレクトリに展開する。利用できる版は `apt-cache search '^linux-image-[0-9].*-amd64$'` で確認して置き換える。ホストにカーネルをインストールする必要はない。

```bash
cargo build --locked --release -p edge-bot
guest=$(mktemp -d)
(
  cd "$guest" &&
  apt-get download linux-image-6.12.117+deb13-amd64 &&
  dpkg-deb --extract ./linux-image-*.deb unpacked
)
kernel=$(find "$guest/unpacked/boot" -type f -name 'vmlinuz-*' -print -quit)
modules=$(find "$guest/unpacked" -type d -path "*/lib/modules/${kernel##*/vmlinuz-}" -print -quit)

# 1 条件を短く試す
python3 tools/measurement/loss/run.py --kernel "$kernel" --modules "$modules" \
  --seconds 10 --loss 3 --seed 701

# 4 条件 × 3 回を測る（約 14 分）
python3 tools/measurement/loss/run.py --kernel "$kernel" --modules "$modules"
```

既定の出力先は `out/loss-<UTC日時>`。既存のディレクトリは上書きしない。`--out` で新しいディレクトリ、`--bot` でボットのパスを指定できる。`--loss` を省略すると全 12 試合を実施する。集計と中継プログラムの検査だけなら QEMU とカーネルは不要。

```bash
python3 -m unittest discover -s tools/measurement/loss -v
rustfmt --edition 2024 --check tools/measurement/loss/bridge.rs
rustc --edition 2024 -D warnings -C target-feature=+crt-static \
  tools/measurement/loss/bridge.rs -o "$guest/bridge"
```

## 測定の仕組み

```text
ホスト上の edge-bot ⇄ ローカル中継 ⇄ 専用ソケット
                                      ⇅
                        Linux ゲスト内で TCP を 8 本確立
                        受信側の netem で片道 20 ms と損失を加える
                                      ⇅
ホスト上の workerd ⇄ ローカル中継 ⇄ 専用ソケット
```

- [実行ツール](../tools/measurement/loss/run.py) が各試合のために[ゲスト](../tools/measurement/loss/guest.py)を作る。QEMU は TCG、1 vCPU、256 MiB、仮想 NIC なし。ホストでは一時ディレクトリの Unix ソケットとループバックだけを使い、中継先は `127.0.0.1:8787` に固定した。ホストの回線や経路を変更する操作はない。
- [中継プログラム](../tools/measurement/loss/bridge.rs) はゲストの起動プロセスとして動く。ボットごとに 1 本の TCP 接続を用意した後、WebSocket 接続の開始前にゲストのループバック（`lo`）の受信パケットを `ifb0` に転送して netem を適用する。両方向のデータと ACK が片道ごとに一度通過する。TCP が再送するため、破棄率と Snapshot の欠落率は別の値になる。
- 8 人、入力 60 Hz、アプリの Ping 2 Hz、`timer=interval`、配信 30 Hz、ウォームアップ 0 秒。全員の参加から 60 秒測る。シード 701 は 0 → 1 → 3 → 5%、702 は 5 → 3 → 1 → 0%、703 は 1 → 5 → 0 → 3% の順で実行。シードをそろえてもスケジューリングやパケットの分割が変わるため、同一の数値は保証されない。
- 試合ごとにボットの CSV、要約（`.log`）、ゲストのログ（`.vm`）を保存する。[集計処理](../tools/measurement/loss/report.py) がゲストの遅延・損失率・シード、開始時と終了時のカウンター、全員の接続と正常終了、受信間隔の合計時間を確認してから `summary.csv` に 1 行追記する。実測の損失率は終了時の破棄数を送出数と破棄数の和で割ったもの。終了時にまだキューにあるパケットは含めない。

## 測定環境と限界

リポジトリ [e43f83d](https://github.com/otomatty/edge-strike/commit/e43f83daccdb4e834ebd2c69db3e554b2d441e2a) のサーバーと、[15a36b8](https://github.com/otomatty/edge-strike/commit/15a36b8476e6ac68f2cf9624c5bffd03bdeef3f9) のボットを使用。計測時はボットを `cargo build --locked --release -p edge-bot` でビルドした。サーバーは `worker-build --release` の WASM をローカルの Wrangler 4.173.1 で実行し、ローカルの観測機能は停止した。ランタイムが対応する日付は 2026-12-08。ゲストは Linux 6.12.117+deb13-amd64、QEMU 10.0.13、iproute2 6.15.0、BusyBox 1.37.0。

仮想回線では、ゲストの実行待ち、中継のバッファリング、同じホストの負荷も受信間隔に含まれる。[netem の制約](https://github.com/iproute2/iproute2/blob/v6.15.0/man/man8/tc-netem.8#L252-L262) によれば、実回線に近い TCP 性能を測るには受信側の入口で遅延を加える必要がある。このため、送出側に遅延を加えた予備試験と受信側に遅延を加えた本試験を分け、表には本試験の結果だけを掲載した。

東京の実回線や Windows の TCP、Cloudflare 本番の配信間隔、デスクトップ版の描画間隔はこの試験の対象外。0% の試合を対照にして、ネットワーク構成を決める前に実回線でも確認する。

## 仕様の出典

2026-12-13 に確認。

- [Linux の CPU 時間の分類](https://github.com/torvalds/linux/blob/v6.12/Documentation/filesystems/proc.rst#L1549)
- [iproute2 6.15.0 の tc-netem マニュアル](https://github.com/iproute2/iproute2/blob/v6.15.0/man/man8/tc-netem.8)（遅延・ランダム損失・シードと制約）
- [QEMU 10.0 の起動オプション](https://github.com/qemu/qemu/blob/v10.0.0/qemu-options.hx#L3024)（仮想 NIC の無効化と専用ソケット）
- [Cloudflare の WebSocket](https://developers.cloudflare.com/durable-objects/best-practices/websockets/)
