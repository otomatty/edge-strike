# edge-strike クライアント

このクライアントは画面のない環境で実装・検証しており、実際の画面では一度も確認していません。GPU のある PC で末尾のチェックリストを確認してください。

## 起動

Rust 1.97.1 以上と、描画できる環境が必要です。Linux のシステムライブラリは [CLAUDE.md](../CLAUDE.md#ビルドの前提) を参照してください。リポジトリのルートで実行します。

```sh
cargo run -p edge-client
cargo run -p edge-client --release
cargo run -p edge-client -- --preset low
```

## ブラウザ版（検証用）

ロビーから部屋に入り、試合サーバー (`server-do`) と WebSocket でつないで、同じ部屋の相手と撃ち合えるかを確かめるための最小構成です。

- 入口は `client/web/` の Worker (`edge-strike-web`) です。`/` がロビー、`/play?room=<部屋名>` がゲーム画面、`/api/room/<部屋名>/info` が部屋の人数 (試合サーバーへサービスバインディングで中継) です。
- 画面のファイルは `client/web/lobby.html`、`client/web/play.html`、`client/web/check.html` と、`client/web/build.sh` で作る `pkg/edge_client.js`、`pkg/edge_client_bg.wasm` です。Worker は `ASSET_BASE` (配信用ブランチ `web-dist` のコミット) からこれらを取って返します。wasm は `gzip -9` で圧縮した `edge_client_bg.wasm.gz` を置き、圧縮したまま返します。
- `/check?room=<部屋>` は描画せずに通信だけを確かめるページです。ゲームと同じ形式で試合サーバーにつなぎ、部屋の人数、ティック、往復の時間、命中数を出します。WebGL2 が使えない環境（GPU の無いブラウザなど）で使います。`?server=ws://127.0.0.1:8787` で試合サーバーを差し替えられます。
- 通信するときはサーバーの仮の部屋 (`server-do/src/room.rs` の `ARENA_LIMIT` と `BLOCKERS`) と同じ配置の広場 `MapDef::arena` を使います。
- 自分と相手の位置はサーバーのスナップショットをそのまま使います (クライアント予測なし)。命中はサーバーが数えた数 (`SERVER HITS`) を出すだけで、体力・勝敗・ジャンプはまだありません。

```sh
./client/web/build.sh      # pkg/ を作る
# lobby.html、play.html、check.html、edge_client.js、edge_client_bg.wasm.gz を web-dist ブランチに置き、
# wrangler.toml の ASSET_BASE をそのコミットに合わせる
cd client/web && npx wrangler deploy
```

### ローカルで確かめる

画面の確認はローカルの PC で行います（クラウドのブラウザには WebGL2 がなく、ゲーム画面を描けない）。bash（Windows では Git Bash）でターミナルを 3 つ使います。

```sh
# 1. 試合サーバー（初回のビルドは数分かかる。手順の詳細は docs/measurement.md の「ローカルで動かす」）
cargo install "worker-build@^0.9"
cd server-do && npx wrangler dev --port 8787

# 2. ブラウザ版をローカルの試合サーバー向けにビルドする（初回だけ準備が要る）
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130   # Cargo.lock の wasm-bindgen と同じ版
EDGE_SERVER_URL=ws://127.0.0.1:8787 ./client/web/build.sh

# 3. 画面のファイルを配る
python -m http.server 8000 --directory client/web
```

ブラウザで次を開いて確かめます。

1. `http://localhost:8000/play.html?room=room-1` を開くと、広場が描かれ、左上に `ONLINE` と自分の番号 (`P0`) が出る。
2. 同じ URL を 2 つ目のタブで開くと、`PLAYERS 2` になり、相手が赤いカプセルで見える。
3. 相手を狙って撃つと、左上の `SERVER HITS` が増える。
4. 描画が出ないときは、`http://localhost:8000/check.html?room=room-1&server=ws://127.0.0.1:8787` で通信だけを確かめられる。

ロビー (`lobby.html`) の人数表示は Worker の中継を使うため、この手順では出ません。

## 操作

| 操作 | 入力 |
| --- | --- |
| カーソルを捕捉 | 左クリック |
| カーソルを解放 | Esc |
| 視点を動かす | マウス移動 |
| 前後左右に歩く | W / S / A / D |
| 前進時にダッシュ | 左 Shift を押しながら W |
| しゃがむ | 左 Ctrl または C を押し続ける |
| ジャンプ | Space |
| 射撃・連射 | 左クリック・左ボタンを押し続ける |
| リロード | R |

捕捉に使った左ボタンはいったん離してから射撃します。弾倉が空で予備弾がある場合は、引き金を押すとリロードします。

## 設定

| 引数 | 内容 |
| --- | --- |
| `--config PATH` | 設定ファイル。既定は作業ディレクトリの `edge-strike.ron` |
| `--assets DIR` | アセットのルート。既定はリポジトリの `assets/`。指定したディレクトリの直下に `props/` を置く |
| `--preset low\|medium\|high` | 描画プリセット |
| `--resolution-scale N` | 3D 描画解像度の倍率（0.5〜1.0） |
| `--shadows off\|low\|high` | 平行光源の影の品質 |
| `--view-distance M` | 描画距離（m） |
| `--fps-limit N` | フレームレートの上限（0 は無制限） |
| `--vsync true\|false` | 垂直同期 |
| `--fov DEG` | 垂直視野角（度） |
| `--width PX`、`--height PX` | ウィンドウの幅と高さ |
| `--fullscreen[=true\|false]` | 枠なし全画面 |
| `--sensitivity N` | マウス感度（rad/px） |
| `--invert-y[=true\|false]` | マウスの上下を反転 |
| `--debug-collision` | 小物の当たり判定の箱を線で表示 |
| `-h`、`--help` | 引数のヘルプ |

| プリセット | 3D 解像度倍率 | 影 | 描画距離 | FPS 上限 |
| --- | ---: | --- | ---: | ---: |
| low | 0.60 | Off | 60 m | 60 |
| medium（既定） | 0.85 | Low | 100 m | 120 |
| high | 1.00 | High | 160 m | 無制限 |

共通の既定値は垂直同期オン、垂直視野角 80 度、1280 × 720 のウィンドウ表示です。影は Low で 1024 px・1 カスケード・最大 24 m、High で 2048 px・4 カスケード・最大 72 m です。影の距離は描画距離でも制限されます。

倍率が 1 未満の場合は 3D を縮小した画像に描き、ウィンドウ全体へ拡大します。HUD はウィンドウ解像度で描画します。ウィンドウをリサイズすると 3D の画像サイズも同じ倍率で更新します。FPS 上限と垂直同期を両方有効にすると、遅い方に従います。既定の描画距離はマップ全体を収められるため、距離による非表示は `--view-distance 10` で確認できます。

### 設定ファイルの例

```ron
(
    graphics: (
        preset: Medium,
        fps_limit: 90,
        vsync: false,
    ),
    controls: (
        mouse_sensitivity: 0.003,
        invert_y: false,
        pitch_limit: 1.553343,
    ),
)
```

既定値に設定ファイルを重ね、最後にコマンドライン引数を適用します。各段階でプリセットの値を適用してから個別の項目を上書きします。コマンドラインでプリセットを指定すると、倍率・影・描画距離・FPS 上限をそのプリセットの値に置き換え、垂直同期・視野角・ウィンドウ設定を引き継ぎます。設定ファイルがない場合は既定値と引数を使い、読み込みや構文に問題がある場合は警告を出します。上下の視点制限 `pitch_limit` はラジアン指定で、既定値は 89 度です。

## 構成

| 担当 | プラグイン |
| --- | --- |
| 設定 | `SettingsPlugin`、`GraphicsApplyPlugin` |
| 入力・カーソル | `ClientInputPlugin`、`CursorWindowPlugin` |
| プレイヤー・カメラ | `PlayerPlugin`、`PlayerCameraPlugin` |
| 武器 | `WeaponPlugin` |
| 的 | `TargetPlugin`、`TargetRenderPlugin` |
| マップ | `MapPlugin`、`MapRenderPlugin` |
| HUD | `HudPlugin` |

```text
PreUpdate    入力を集める → PlayerIntent、LookAngles
                    ↓
FixedUpdate  60 Hz で移動、的、武器・命中判定を進める → SimState、TargetHit
                    ↓
PostUpdate   足元の位置と目の高さを補間し、カメラ、的と HUD を表示する
```

`HeadlessClientPlugins` は入力とシミュレーションを組み立てます。`ClientPlugins` はこれに描画とウィンドウ向けの処理を足します。通信の追加時は固定刻みごとに `PlayerIntent` を送り、サーバーの結果で `SimState` を補正し、クライアントの `hit::hitscan` を `edge_shared::hit` に置き換える想定です。

## 調整する数値の場所

| 項目 | 場所 |
| --- | --- |
| 移動・ジャンプ・プレイヤーの箱 | [shared/src/movement.rs](../shared/src/movement.rs) の `MoveTuning::DEFAULT` |
| 立ち・しゃがみの目の高さと変化速度 | `MoveTuning::DEFAULT` の `standing_eye_height`、`crouching_eye_height`、`eye_height_speed`（既定 6.0 m/s） |
| 連射・弾数・反動・リロード | [weapon.rs](src/weapon.rs) の `WeaponSpec::KESTREL` |
| 的の体力・復活と明滅時間 | [target.rs](src/target.rs) の `TARGET_HEALTH`、`RESPAWN_SECONDS`、`FLASH_SECONDS` |
| プリセット・影・視点・ウィンドウ | [settings.rs](src/settings.rs) の `GraphicsSettings::from_preset`、`apply_shadows`、`ControlSettings::default`、`GraphicsSettings::window` |
| GLB のパスと箱の寸法・配置 | [map.rs](src/map.rs) の `PropKind::asset_and_size` と `MapDef::practice` |

## GPU のある PC での確認項目

- [ ] 起動してパニックせず、試し撃ち場から操作を始められる。起動時の値は `settings.rs`、初期位置は `map.rs` の `MapDef::practice`。
- [ ] 小物の GLB が表示され、向きと大きさが正しい。`map.rs` のパス表と配置を参照。
- [ ] `--debug-collision` で箱の線と見た目が合う。`map.rs` の `PropKind::local_bounds`、`PropDef::aabb`、`spawn_collision_lines`。
- [ ] 歩き、ダッシュ、しゃがみの速さと、入力を離したときの止まり方が自然。`MoveTuning::DEFAULT` の速度、加速度、摩擦。
- [ ] ジャンプの高さと滞空時間、左のブロックから床の木箱、ブロック上の木箱、コンテナへ上れること。`MoveTuning::DEFAULT` の `jump_speed`・`gravity` と `MapDef::practice` の配置。
- [ ] 梁をしゃがんでくぐれ、壁や小物の角に不自然に引っかからない。`MoveTuning::DEFAULT` の `crouching_height`・`standing_height`・`radius` と `MapDef::practice` の寸法。
- [ ] 視点の感度と上下の制限、左クリックでの捕捉、Esc での解放が正しい。`settings.rs` の `ControlSettings` と `input.rs` の `collect_input`・`sync_cursor_window`。
- [ ] 射撃の連射速度、反動と復帰、リロード、ヒットマーカーと的の反応が適切。`WeaponSpec::KESTREL`、`target.rs` の体力・復活と明滅時間、`hud.rs` の `HIT_MARKER_SECONDS`。
- [ ] HUD の位置と文字が読みやすい。`hud.rs` の `spawn_hud` に位置・余白・文字サイズがある。
- [ ] 影を `off`・`low`・`high` で比較し、`--view-distance 10` で遠い小物が消える。`settings.rs` の `apply_shadows` と `map.rs` の `cull_props`。
- [ ] `--resolution-scale 0.5` と `1.0` で 3D の精細さが変わり、リサイズしても HUD が読みやすい。`settings.rs` の `scene_image_size`。
- [ ] `--fps-limit 30` と `0`、`--vsync true` と `false` を切り替えて測る。低スペック機でもリリースビルドで各プリセットの FPS を測る。`settings.rs` の `frame_wait`、`window`、`from_preset`。
- [ ] 60 Hz を超える画面で、移動としゃがみ切り替え時の目の高さがなめらかに見える。`player.rs` の `SIM_HZ`、`present_player`、`present_camera` と `MoveTuning::DEFAULT` の `eye_height_speed`。
- [ ] `--fullscreen` で枠なし全画面になり、表示と HUD が画面を追従する。`settings.rs` の `GraphicsSettings::window`。

## 既知の制限

- 段差を自動で乗り越える処理はありません。小物は Y 軸の 90 度単位で配置でき、当たり判定は軸に平行な箱です。
- デスクトップ版は通信しません。音と武器のモデル表示はありません。射撃と的の状態はローカルで処理します。
- 小物の LOD、当たり判定の外部定義、ライトのベイク、動的解像度は未実装です。
