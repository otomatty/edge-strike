# 試合サーバーのデプロイ

```text
┌────────────────────────────────────────────┐
│               PR のチェック                │
│            CI          dry-run             │
└────────────────────────────────────────────┘
                      ↓
┌────────────────────────────────────────────┐
│               main へマージ                │
└────────────────────────────────────────────┘
                      ↓
┌────────────────────────────────────────────┐
│               deploy ジョブ                │
│     テスト → wrangler deploy → /health     │
└────────────────────────────────────────────┘
                      ↓
┌────────────────────────────────────────────┐
│             ローカル PC で検証             │
│          計測ボット、Bevy の画面           │
└────────────────────────────────────────────┘
```

| ワークフロー | きっかけ | すること |
|---|---|---|
| CI | PR、`main` への push | 書式、lint、テスト、WASM ビルドとローカルの WebRTC 結合試験を確認する |
| 試合サーバーのデプロイ | 対象パスを変更する PR | テスト後、`wrangler deploy --dry-run` でデプロイ用ビルドを確認する |
| 試合サーバーのデプロイ | 対象パスを変更する `main` への push、または `main` を指定した手動実行 | テスト後、本番にデプロイし、取得した URL の `/health` が `ok` を返すことを確認する。URL を取得できない場合も失敗になる |

対象パスは `server-do/**`、`shared/**`、`Cargo.toml`、`Cargo.lock`、`rust-toolchain.toml`、`.github/workflows/deploy.yml`。

## デプロイせずに通信対戦を検査する

通常の `cargo test --workspace` ではサーバーが必要な試験を除外する。CI は別のステップで [workerd](https://github.com/cloudflare/workerd/tree/v1.20261211.1) にビルド済みの試合コードを読み込み、[中継と一緒に起動](../tools/ci/local_match.py)する。2人の勝敗と復活、6秒遅れた参加、途中退出、描画停止、ローカルの模擬 SFU API との交渉を検証する。接続先は同じマシン内。実際の Cloudflare Realtime の品質や認証は別途確認する。

Linux で再現する場合は、リポジトリのルートで次を実行する。中継の探索先は Cargo のビルド先（既定の `target` または指定済みの `CARGO_TARGET_DIR`）の `debug/edge-relay`。独自の配置は `--relay` で指定できる。前提は通常の [ビルド環境](../CLAUDE.md#ビルドの前提)、Python 3.11 以上と Node.js 22 以上。バージョンは2026年12月14日に確認した [worker-build](https://crates.io/crates/worker-build/0.9.0) と [workerd](https://www.npmjs.com/package/workerd/v/1.20261211.1) を使う。

```sh
cargo install --locked worker-build@0.9.0
(cd server-do && worker-build --release)
npm install --prefix target/edge-runtime --no-save workerd@1.20261211.1
cargo test --locked --workspace --no-run
python3 tools/ci/local_match.py --workerd target/edge-runtime/node_modules/.bin/workerd -- \
  cargo test --locked --workspace --test duel --test realtime --bin edge-relay -- \
  --include-ignored --test-threads=1
```

- 試合サーバーのポートは自動割り当て。永続化と外向き通信を無効にした[試験用の設定](../tools/ci/match.capnp)を使い、待受通知と `/health` を確認する。外部サービスのシークレットは不要。
- 中継は `127.0.0.1:8790`。ポートが使われていたら既存の中継に接続せず終了する。標準以外のビルド先を使う場合は `--relay` に実行ファイルのパスを指定する。
- テストが失敗した場合も起動した中継と試合サーバーを終了する。CI の `--config` は依存の最適化とデバッグ情報を省くための指定。

## 初回の設定

1. Cloudflare のダッシュボードで **Account API tokens** を開く。テンプレート **Edit Cloudflare Workers** からトークンを作り、対象をデプロイ先の 1 アカウントに絞る。
2. GitHub の **Settings > Environments > production** または **Settings > Secrets and variables > Actions** に、`CLOUDFLARE_API_TOKEN` と `CLOUDFLARE_ACCOUNT_ID` を登録する。`production` は初回実行で自動作成される。環境にシークレットを登録する場合は先に作成してよい。環境への登録例は `gh secret set CLOUDFLARE_API_TOKEN --env production`。
3. 承認を挟みたい場合は `production` に **Required reviewers** を設定する。

## 手動実行と切り戻し

- 手動実行は **Actions > 試合サーバーのデプロイ > Run workflow** で `main` を選ぶか、`gh workflow run deploy.yml --ref main` を実行する。
- デプロイ先の URL と `/health` の結果は、Actions の実行結果の要約で確認できる。
- 切り戻すには、該当コミットを revert して `main` に入れる。Durable Object のマイグレーションを含む変更は、戻す前に内容を確認する。

## ローカル PC での検証

計測ボットは [計測手順](measurement.md#4-デプロイ後に測る) に沿って実行し、Bevy の画面は `cargo run -p edge-client` で確認する。CI は書式・lint・テスト・ビルドだけを確認する。

CI では `cargo test --locked --workspace` で全パッケージを対象にする。`--workspace` を省くと、既定の `shared` と `bot` だけが実行される。クライアントは画面を開かずに、試合サーバーはネイティブでロジックをテストする。これとは別にサーバーを WASM 向けにチェックする。テスト時の依存の最適化とデバッグ情報の省略は CI のコマンドだけに適用する。

Wrangler を更新するときは [deploy.yml](../.github/workflows/deploy.yml) の `WRANGLER_VERSION` を変更する。ブラウザ版の検証ビルドに使う `client/web/` は `main` にないため、このワークフローの対象外。

## 同じPCで対戦を試す追加キット（確認日 2026-12-14）

Desktop の手動実行で `bundle` に `local-match` を選ぶと、Windows と Linux のローカル試合サーバー用 ZIP を作成する。既定の `client` は従来どおりゲーム単体を作成する。同じブランチで両方を実行し、各 OS に対応する ZIP を別々に展開する。[キットの操作手順](../tools/desktop/local-match.md) も参照。

```sh
gh workflow run desktop.yml --ref main -f bundle=client
gh workflow run desktop.yml --ref main -f bundle=local-match
```

キットは `edge-host` が同梱の workerd を起動し、[CIと共通の設定](../tools/ci/match.capnp) で動かす。サーバーはループバックの空きポートで待ち受け、外向きのリクエストを無効にする。起動通知と `/health` を確認した後、そのポートにだけ接続する中継を起動する。中継は `127.0.0.1:8790` を使う。先に使っているプロセスがある場合は起動に失敗する。

配布前の検査では作成した ZIP を展開し、別の作業フォルダーから `edge-host --check` を起動する。1対1と2対2の両方で各クライアントが WebRTC で入室し、異なる参加番号を取得して、全員の入力を反映した対戦中の状態を受け取るまで確認する。終了後は同時に起動した試合サーバーと中継を停止する。この検査にゲーム画面や本番の設定は不要。

- 試合コードは [worker-build 0.9.0](https://crates.io/crates/worker-build/0.9.0) でビルドする。
- [workerd 1.20261211.1 のパッケージ定義](https://registry.npmjs.org/workerd/1.20261211.1) に合わせ、[Windows x64](https://www.npmjs.com/package/@cloudflare/workerd-windows-64/v/1.20261211.1) と [Linux x64](https://www.npmjs.com/package/@cloudflare/workerd-linux-64/v/1.20261211.1) の実行ファイルと [同版のライセンス](https://github.com/cloudflare/workerd/blob/v1.20261211.1/LICENSE) を同梱する。

## 出典（確認日 2026-12-11）

- シークレット名とトークンのテンプレート。 [Cloudflare「GitHub Actions」](https://developers.cloudflare.com/workers/ci-cd/external-cicd/github-actions/)
- Wrangler 4.173.1 は Node.js 22.19.0 以上が必要。 [npm レジストリ](https://registry.npmjs.org/wrangler/latest) [4.173.1 のパッケージ定義](https://github.com/cloudflare/workers-sdk/blob/wrangler%404.173.1/packages/wrangler/package.json)
- `actions/checkout` v7.0.1 は `3d3c42e5aac5ba805825da76410c181273ba90b1`。 [actions/checkout](https://github.com/actions/checkout)
- `actions/setup-node` v7.2.0 は `8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce`。 [actions/setup-node](https://github.com/actions/setup-node)
- `Swatinem/rust-cache` v2.9.3 は `d1527c8f67ef9af357290475d4af4b0fab8f12e0`。 [Swatinem/rust-cache](https://github.com/Swatinem/rust-cache)

## デスクトップ版の配布物（確認日 2026-12-13）

[actions/upload-artifact v7.0.2 の入力定義](https://github.com/actions/upload-artifact/blob/cf430e030ddbb5b0abf93d22962f4752f3646cd9/action.yml) に従い、Desktop では OS ごとに作成した ZIP を `archive: false` でそのまま保存する。この指定ではファイル名が成果物の名前になる。実行方法は [クライアントの配布手順](../client/README.md#配布ファイルと素材の再作成) を参照。

### 展開後の検査（確認日 2026-12-14）

Windows と Linux の両方で、作成直後の ZIP を一時フォルダーに展開し、`--help` とゲーム画面の起動を確認する。別の作業フォルダーから `--assets` を省略して起動し、960×540 のタイトル画面から取った96×54個の画素が1,200色を超えるまで待つ。タイムアウトや異常終了があれば配布物を更新しない。

- Windows は PowerShell 7（`pwsh`）を使う。DirectX 12 のソフトウェア描画を選び、起動したプロセスのゲーム画面を [PrintWindow](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-printwindow) で取得する。ウィンドウを閉じて終了コードを確認する。[2画面での検証](https://github.com/otomatty/edge-strike/actions/runs/49277406535)で最初のクライアントの終了に31.3秒かかったため、終了待ちの上限は45秒にした。
- Linux は [Xvfb](https://manpages.debian.org/stable/xvfb/xvfb-run.1.en.html) の専用画面を使う。[ImageMagick](https://imagemagick.org/script/import.php) でゲーム画面を縮小し、色数の確認後に [xdotool](https://manpages.debian.org/stable/xdotool/xdotool.1.en.html) で上矢印と Enter を送って正常終了を確認する。通常のビルド環境に `xvfb xauth xdotool imagemagick libxkbcommon-x11-0 libxi6 libxcursor1 libxrandr2 libvulkan1 mesa-vulkan-drivers` を加える。

Windows での実行例

```powershell
cargo build --release --locked -p edge-client
python tools/desktop/package.py target/release/edge-client.exe edge-strike-Windows.zip --window-test
```

Linux での実行例

```sh
cargo build --release --locked -p edge-client
python3 tools/desktop/package.py target/release/edge-client edge-strike-Linux.zip --window-test
```

背景が読み込まれず空のウィンドウになる、正常に終了できないといった問題を検出する。表示内容の細部、実機での操作感、音声、描画性能、本番への接続は別に確認する。
