# edge-strike の作業ルール

オンライン FPS(仮称 edge-strike)。クライアントは Rust + Bevy、試合サーバーは Cloudflare Durable Objects(Rust → WASM)。
全体の方針と進め方は [issue #1](https://github.com/otomatty/edge-strike/issues/1) にある。作業の前に読む。

## 守ること
- 会話、コミットメッセージ、ドキュメント、コードのコメントは日本語で書く。識別子は英語。
- 名前・マップ・武器・キャラクターのデザインは独自のものにする。既存のゲームの名前、固有のデザイン、マップの構成を写さない。
- キーやトークンをコミットしない。Gemini API のキーは環境変数 `GEMINI_API_KEY` で渡す(手元では `.env`。`.env` は `.gitignore` に入っている)。
- 生成した素材(GLB、画像、音声)は、生成したスクリプトとプロンプトを `tools/` に残し、同じものを作り直せるようにする。
- 出典のある判断(仕様、料金、モデル ID、利用規約)は、issue か `docs/` に出典の URL と確認した日付を添えて残す。
- デプロイは対象の変更を main にマージすると GitHub Actions が行う。Claude は `wrangler deploy` を手で実行しない。 [デプロイ手順](docs/deploy.md)
- PR は依頼されたときだけ作る。1 つの PR は 1 つのレーン、または 1 つの issue の範囲に収める。

## フォルダと持ち主
並列で進めるため、レーンごとに触ってよい場所を分けている。自分のレーン以外の場所を変えたいときは、変更せずに issue にコメントで依頼する。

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

`Cargo.lock` は依存を足すと変わる。衝突したら、取り込み先の `Cargo.lock` を採ってから `cargo check` で作り直す。

## レーン
| レーン | 内容 | issue |
|---|---|---|
| A | 検証キット: Rust 製 DO と計測ボット | #2 |
| B | 小物・武器のコード生成、LOD | #14 |
| C | Bevy の土台: 移動・視点・射撃(1 人で動く部分。通信は #9 の後) | #10 |
| D | 画像・BGM・音声(Gemini API) | #11、#12 |

## コマンド
```bash
cargo build                 # shared と bot
cargo test                  # shared と bot
cargo fmt --all --check
cargo clippy --workspace --exclude edge-server-do --all-targets -- -D warnings
cargo check -p edge-server-do --target wasm32-unknown-unknown
cargo clippy -p edge-server-do --target wasm32-unknown-unknown -- -D warnings
cargo run -p edge-client    # 画面が要る(GPU のあるローカル PC で)
```

### ビルドの前提
- Rust は 1.97.1 以上(Bevy 0.20.1 の要件)。古ければ `rustup update stable`。
- Linux で `client` をビルドするには、次のシステムライブラリが要る。クラウドのセッションでも、最初に 1 回実行する。
  ```bash
  apt-get update && apt-get install -y libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev pkg-config
  ```
- `client` の初回の `cargo check` は数分かかり、`target/` は 2 GB を超える。
- 骨組みの段階では `edge-server-do` と `edge-client` に「unused dependency `edge-shared`」の警告が出る。各レーンが `shared` を使い始めれば消える。

## 決めごと
- 長さの単位はメートル、時間は秒、角度はラジアン。座標は Bevy に合わせて右手系・Y が上・-Z が前。
- 小物の原点は底面の中心に置く。
- 判定と移動の計算は `shared` に置き、クライアントと DO の両方から同じコードを呼ぶ。`shared` は `wasm32-unknown-unknown` でもビルドできる状態を保つ(スレッド、ファイル、時計に頼らない)。
- Workers の時計は処理中に進まない。時間の計測はボット側で行う。
- 乱数は種を固定して、結果を再現できるようにする。
- Bevy は 0.20 系。API は記憶に頼らず、手元に落ちてきたソースや公式の例で確かめる。

## 実行場所
- クラウドのセッション: リポジトリの中だけで完結する作業(ビルド、テスト、コード生成)。
- ローカル PC: 検証（東京の回線からの計測、パケットロスの再現、Bevy の画面確認）。
- GitHub Actions: CI と Cloudflare へのデプロイ。
- クラウドでは画面を確認できない。Bevy の変更は、`cargo check` とテストまで行い、画面の確認が残っていることを報告に書く。
