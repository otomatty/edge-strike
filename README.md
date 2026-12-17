# edge-strike

Rust + Bevy のクライアントと Cloudflare Durable Objects の試合サーバーで構成するオンライン FPS (仮称)。[構想 (issue #1)](https://github.com/otomatty/edge-strike/issues/1)

## デスクトップで遊ぶ

`cargo run --locked -p edge-client -- --preset low` で起動します。1人でチーム戦を遊ぶには **2 VS 2 / CPU TEAM** を選びます。味方1人と敵2人を CPU が操作します。ソロチャレンジ、交代戦、CPU との1対1、画面分割対戦もオフラインで遊べます。[試合サーバーと中継](docs/realtime-duel.md) を起動すると、各地区で1対1と2対2の通信対戦も試せます。[遊び方と配布手順](client/README.md) を参照してください。

## フォルダと持ち主

| 場所 | 中身 | 持ち主 |
|---|---|---|
| `shared/src/protocol.rs` | 通信のメッセージ型(バイナリ形式) | レーン A |
| `shared/src/hit.rs` | 当たり判定 | レーン A |
| `shared/src/movement.rs` | 移動の計算(クライアント予測とサーバーで共用) | レーン C |
| `shared/src/constants.rs`、`shared/src/lib.rs`、`shared/Cargo.toml` | 定数、モジュール宣言、依存 | 土台(変えるときは単独の PR) |
| `server-do/` | 試合サーバー(Durable Object) | レーン A |
| `bot/` | 計測ボット | レーン A |
| `docs/measurement.md` | 計測手順 | レーン A |
| `.github/workflows/`、`docs/deploy.md` | CI とデプロイの設定・手順 | 土台 |
| `client/` | Bevy クライアント | レーン C |
| `tools/props/`、`tools/weapons/`、`assets/props/`、`assets/weapons/` | 小物・武器のコード生成と GLB | レーン B |
| `tools/gemini/`、`assets/concept/`、`assets/textures/`、`assets/audio/` | Gemini での素材生成 | レーン D |
| ルートの `Cargo.toml`、`Cargo.lock`、`CLAUDE.md`、`README.md`、`.gitignore` | 共通の設定 | 土台(変えるときは最小限にし、PR の説明に書く) |

## ビルドとテスト

```bash
cargo build  # shared と bot
cargo test   # shared と bot
cargo fmt --all --check
cargo clippy --workspace --exclude edge-server-do --all-targets -- -D warnings
cargo check -p edge-server-do --target wasm32-unknown-unknown
cargo check -p edge-client
```

ビルドの前提(Rust のバージョン、Linux のシステムライブラリ)と作業ルールは [CLAUDE.md](CLAUDE.md) にある。

GitHub Actions の CI と試合サーバーのデプロイについては [デプロイ手順](docs/deploy.md) を参照。
