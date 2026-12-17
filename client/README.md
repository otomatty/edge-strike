# edge-strike クライアント

## 遊び方

配布用 ZIP は展開して、フォルダ内の `edge-client`（Windows は `edge-client.exe`）を起動します。同梱の `assets` を隣に置いてください。Linux では実行権限が失われていたら `chmod +x edge-client` を実行します。Vulkan など Bevy 対応の描画環境が必要です。重い場合は `./edge-client --preset low` を試してください。

- **PLAY SOLO** で60秒間に12個以上の的を倒すとクリアです。オレンジの的は3回当てると1点で、3秒後に復活します。残弾をすべて使うとその時点で終了します。
- **TWO PLAYERS** は1台のPCでの交代戦です。1人目の結果が出たら交代し、**START PLAYER 2** を選びます。同じ条件で得点を比べ、同点なら引き分けです。
- ローカル対戦では **Esc** で一時停止し、**RESUME** で再開、**END MATCH** でメニューに戻ります。結果画面の **PLAY AGAIN** で再挑戦できます。Enter でも開始・再開・再挑戦ができます。BEST は起動中の最高得点です。
- **SETTINGS** の各行をクリックすると、感度、上下反転、視野角、FPS 上限、垂直同期、全画面表示、影の品質、音量が切り替わります。画面で変更した項目だけを作業ディレクトリの `edge-strike.local.ron` に自動保存します。`--config` 指定時はそのファイルの拡張子を `.local.ron` に置き換えた場所に保存します。

メニューは上下キーまたは Tab で移動し、Enter で選択できます。**SETTINGS → KEY BINDINGS** では、行を選んで割り当てたいキーを押します。

- 前後左右、ジャンプ、ダッシュ、しゃがみ、リロードを変更できます。選べるのは英字（2人目用の I・J・K・L・M・N・O・U を除く）、上段の数字、Space、左 Ctrl、左 Shift です。
- すでに使っているキーを選ぶと、2つの操作を交換します。割り当てられないキーを押した場合は別のキーを選び直してください。Esc で入力を取り消し、**RESTORE DEFAULT KEYS** で操作を初期設定に戻せます。
- C は、しゃがみが左 Ctrl のままで C が未使用のときだけ、しゃがみにも使えます。タイトル下の操作案内も割り当てに合わせて変わります。

既定値、設定ファイル、画面で保存した値、起動引数の順に適用します。起動引数はその回だけ有効です。保存済みのファイルを読み取れない場合は上書きせず、変更時に **SAVE FAILED** と表示します。ファイルを退避してから再起動すると、新しい設定を保存できます。

クラウドの Linux デスクトップでソフトウェア描画による起動と画面遷移を確認しました。実機 GPU での性能と音量バランスは未確認です。

## ソースから起動

Rust 1.97.1 以上と、描画できる環境が必要です。Linux のシステムライブラリは [CLAUDE.md](../CLAUDE.md#ビルドの前提) を参照してください。リポジトリのルートで実行します。

```sh
cargo run -p edge-client
cargo run -p edge-client --release
cargo run -p edge-client -- --preset low
```

## 通信対戦を試す

通常起動では通信しません。同じ PC で [試合サーバーと中継](https://github.com/otomatty/edge-strike/blob/main/docs/realtime-duel.md#始め方) を起動してから、クライアントを2つ開きます。

1. タイトルの **DUEL / NETWORK** を選びます。
2. **ROOM CODE** に同じ部屋名を入力します。半角の英数字、ハイフン、下線が使えます。大文字と小文字は区別します。
3. 既定の中継で遊ぶ場合は **RELAY** をそのままにします。変更するときは Tab またはクリックで欄を切り替え、信頼できる接続先を入力します。Ctrl+A で全選択、Ctrl+V で貼り付けができます。
4. **JOIN ROOM** または Enter で参加します。入力中は接続しません。Esc でタイトルに戻ります。

起動時に部屋名を指定すると、メニューを開かずに参加できます。次のコマンドを2つの端末で実行します。

```sh
cargo run --locked --release -p edge-client -- --realtime-room port-01
```

ビルド済みの Linux 版では `./edge-client --realtime-room port-01`、Windows 版では `.\edge-client.exe --realtime-room port-01` で起動します。クライアントだけを収録した配布用 ZIP には試合サーバーと中継が含まれません。

中継の待受ポートを変更した場合は、両方のクライアントで指定します。

```sh
./edge-client --realtime-room port-01 --relay-url ws://127.0.0.1:9100
```

- 接続先には中継のルートを指定します。既定は `ws://127.0.0.1:8790` です。外部の中継には信頼できる運営者の `wss://` を使ってください。認証情報、パス、クエリ、フラグメントは指定できません。接続先と部屋名は設定ファイルには保存しません。
- **CONNECTING** で接続し、**PREPARING MAP** で描画を準備します。**WAITING FOR PLAYER** の間は相手待ちです。2人がそろうと試合が始まります。左の **YOU** が自分、右の **RIVAL** が相手の得点です。
- 通信対戦は一時停止できません。ウィンドウを切り替えると自分の操作だけを止めます。画面をクリックして操作を再開します。**Esc** で退出すると相手には **MATCH ENDED** を表示します。
- **NO LINK** のときは、指定した接続先（既定は同じ PC のポート8790）に中継があること、試合サーバーの起動と空き枠を確認してください。途中で切れた場合は **LINK LOST** です。**REJOIN ROOM** で同じ部屋に新しく接続します。**EDIT ROOM** で部屋名と接続先を訂正できます。中断した試合の得点は引き継ぎません。
- 部屋名は1〜64文字の英数字、下線、ハイフンを使えます。例はローカルの動作確認用です。インターネットへの中継の公開、認証、対戦相手の自動検索は含まれません。

## 1対1で遊ぶ

タイトル右下の **DUEL MAP** をクリックするか、左右キーで地区を選んでから **DUEL** を開始します。対戦後も選択は残ります。起動時に地区を指定するには `--arena` を使います。ソロと交代戦は引き続き **練習場**（56 × 72 m）で行います。

| ボタン | 地区 | 床の外寸 | 起動オプション | 見どころ |
| --- | --- | --- | --- | --- |
| PORT | TIDAL PORT / 船溜まり | 48 × 56 m | `--arena basin`（既定） | 管制棟脇の仕切り、1.8 m の荷役デッキ、屋根付き回廊 |
| MARKET | FIRST BELL / 朝市 | 64 × 92 m | `--arena market` | 屋台の路地、時計広場を見渡せる高さ 3 m の桟敷、商店街 |
| GROVE | SALTBLOOM / 海上温室 | 92 × 104 m | `--arena grove` | 育苗区画、3.75 m の観察回廊、温室沿いの散策路 |
| PLANT | TIDECOIL / 潮力発電所 | 88 × 144 m | `--arena plant` | 橋脚の間、四方から上れる 3.375 m の整備橋、外周の点検路 |

階段は通常の移動だけで上り下りできます。入口は各地区に 4 か所。段の正面の灯りが目印です。短い距離で相手と出会う道は中央の仕切りや橋脚の間にあり、外側の路面のラインをたどると遠くまで見渡せる直線に出ます。

通信で朝市を選ぶ例は `./edge-client --arena market --realtime-room port-01` です。2人で部屋名と地区をそろえてください。地区が違うと **NO LINK** になります。タイトルに戻り、同じ地区で再参加できます。

通信対戦では両方のクライアント、中継、試合サーバーを同じ版のものにそろえてください。地形が異なる旧版との混在を防ぐため、接続時に対戦用の通信バージョン（v4）を確認します。

- **DUEL / VS CPU** はオレンジの腕章を着けた回収隊の工兵との対戦です。**SETTINGS → CPU LEVEL** で EASY、NORMAL、HARD を切り替えます。EASY は見つかってからの猶予が長く、HARD は相手が早く反応します。初期値の NORMAL は従来と同じ強さです。体力、得点、制限時間はすべての難度で同じです。画面分割と通信対戦には影響しません。
- **DUEL / SPLIT SCREEN** は1台の PC での同時対戦です。左画面が P1（青）、右画面が P2（オレンジ）です。P1 は通常のキーボードとマウス、P2 は次のキーかゲームパッドで操作します。キーボードの同時押し数に制限がある場合はゲームパッドを使ってください。

青の港湾警備兵はスモークゴーグルと通気孔付きの覆面、オレンジの工兵は目だけが見えるバラクラバと迷彩カバー付きのヘルメットを着用します。遠くでは、正面なら胸、横なら腕章、後ろなら背嚢の識別布で見分けられます。

対戦相手は移動中に Kite を胸の前で両手で支え、射撃時は肩に寄せて視線の方向へ向けます。壁に近づくと銃口を立て、しゃがむと膝を曲げて腰を落とします。これらの動きは見た目だけに反映され、射線と当たり判定は変わりません。

1人用と通信対戦では自分の迷彩服の袖、青い識別帯、手袋と腕時計が見えます。画面分割では両者とも手元を隠して視界を広く保ちます。

先に5点取るか、60秒後に得点の高い方が勝ちます。HP が0になると相手に1点が入り、3秒後に復活します。緑色に変わった識別布と **SHIELD** 表示は復活直後の保護を示します。同点なら引き分けです。画面分割では Esc で2人とも一時停止します。

対戦中の右上と結果画面には、直近3回の得点を新しい順に表示します。左から残り時間、得点した側と倒された側、得点後のスコアです。`0:38   YOU > CPU   2-1` は残り38秒の時点で自分が CPU を倒し、2対1になったという意味です。両者の点が同じ更新で増えたときは **BOTH** と表示します。通信対戦ではサーバーの確定情報を使い、こちらからは分からない得点順を推測しません。

| P2 の操作 | キーボード | ゲームパッド |
| --- | --- | --- |
| 移動 | 矢印キー | 左スティック |
| 視点 | I / K で上下、J / L で左右 | 右スティック |
| 射撃 | U | 右トリガー |
| 照準を構える | 右 Ctrl を長押し | 左トリガー |
| リロード | O | 左のボタン（X / □） |
| ジャンプ | N | 下のボタン（A / ×） |
| しゃがむ | M | 右のボタン（B / ○） |
| ダッシュ | 右 Shift | 左スティック押し込み |

## 操作

| 操作 | 入力 |
| --- | --- |
| プレイ開始 | メニューで選択、または Enter |
| 一時停止 | Esc |
| 視点を動かす | マウス移動 |
| 前後左右に歩く | W / S / A / D |
| 前進時にダッシュ | 左 Shift を押しながら W |
| しゃがむ | 左 Ctrl または C を押し続ける |
| ジャンプ | Space |
| 射撃・連射 | 左クリック・左ボタンを押し続ける |
| 照準を構える（ADS） | 右ボタンを押し続ける |
| リロード | R |

照準は約0.18秒で立ち上がり、画面中央を1.45倍に拡大します。感度も同じ割合で下がり、ダッシュが解除されます。リロード中は銃を下ろし、押し続けている場合は完了時に再び構えます。画面分割では各自の視野と照準マークだけが変わります。通常画面では銃床とボルトの後退、銃口の閃光、排莢、手による弾倉の交換も見えます。射撃判定には全モードで従来の反動を含めた視線を使います。

開始や再開に使った左ボタンはいったん離してから射撃します。弾倉が空で予備弾がある場合は、引き金を押すとリロードします。

## 設定

| 引数 | 内容 |
| --- | --- |
| `--realtime-room NAME` | この部屋の通信対戦に直接参加 |
| `--relay-url URL` | 中継のルート。部屋名を指定しなければ参加画面の初期値だけを変更 |
| `--config PATH` | 設定ファイル。既定は作業ディレクトリの `edge-strike.ron` |
| `--assets DIR` | アセットのルート。既定はリポジトリの `assets/`。直下に `props/`、`weapons/`、`desktop/`、`audio/` を置く |
| `--preset low\|medium\|high` | 描画プリセット |
| `--resolution-scale N` | 3D 描画解像度の倍率（0.5〜1.0） |
| `--shadows off\|low\|high` | 平行光源の影の品質 |
| `--view-distance M` | 描画距離（m）。対戦では地区全体が収まる距離が下限です |
| `--fps-limit N` | フレームレートの上限（0 は無制限） |
| `--vsync true\|false` | 垂直同期 |
| `--fov DEG` | 垂直視野角（度） |
| `--width PX`、`--height PX` | ウィンドウの幅と高さ |
| `--fullscreen[=true\|false]` | 枠なし全画面 |
| `--cpu-level easy\|normal\|hard` | CPU 対戦の難度をこの起動中だけ変更 |
| `--sensitivity N` | マウス感度（rad/px） |
| `--invert-y[=true\|false]` | マウスの上下を反転 |
| `--debug-collision` | 小物の当たり判定の箱を線で表示 |
| `-h`、`--help` | 引数のヘルプ |

| プリセット | 3D 解像度倍率 | 影 | 描画距離 | FPS 上限 |
| --- | ---: | --- | ---: | ---: |
| low | 0.60 | Off | 60 m | 60 |
| medium（既定） | 0.85 | Low | 100 m | 120 |
| high | 1.00 | High | 160 m | 無制限 |

練習場と4つの対戦地区では、路面、岸壁、塗装した鋼板、コンテナの波板、木材、麻布に港専用のテクスチャを使います。既定の `medium` では、視点を動かすと濡れた路面に空が映ります。細かな凹凸まで見たい場合は `--preset high`、動作が重い場合は `--preset low` で起動してください。Low は空と反射の画像を共用し、材質ごとの法線と反射特性の読み込みを省きます。動的な影を切っても地面に接する部分の陰影は残ります。

ローカルプレイで **LOADING** が表示されている間は、地形や材質の描画を準備しています。準備が終わると試合の時計が動き始めます。ポーズからの復帰時はすぐに再開します。

共通の既定値は垂直同期オン、垂直視野角 80 度、1280 × 720 のウィンドウ表示です。影は Low で 1024 px・1 カスケード・最大 24 m、High で 2048 px・4 カスケード・最大 72 m です。影の距離は描画距離でも制限されます。

3D は指定の倍率で描き、FXAA で輪郭を滑らかにします。分割プレイでは左右の視点に半幅ずつの画像を割り当てます。HUD はその上にウィンドウ解像度で描画します。ウィンドウをリサイズすると 3D の画像サイズも同じ倍率で更新します。FPS 上限と垂直同期を両方有効にすると、遅い方に従います。対戦では相手と遮蔽物が同時に見えるように、描画距離を地区の対角線以上に保ちます。低画質でも霧の濃さは共通で、遠くの荷物には簡略化したモデルを使います。練習場では指定した描画距離をそのまま使います。

### 設定ファイルの例

```ron
(
    cpu_level: Normal,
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

既定値に設定ファイルと画面で保存した値を順に重ね、最後にコマンドライン引数を適用します。各段階でプリセットの値を適用してから個別の項目を上書きします。コマンドラインでプリセットを指定すると、倍率・影・描画距離・FPS 上限をそのプリセットの値に置き換え、垂直同期・視野角・ウィンドウ設定を引き継ぎます。存在しないファイルは無視し、読み込みや構文に問題がある場合は警告を出します。上下の視点制限 `pitch_limit` はラジアン指定で、既定値は 89 度です。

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
| 試合進行・対戦 | `RoundPlugin`、`DuelViewPlugin` |

```text
PreUpdate    入力を集める → PlayerIntent、LookAngles
                    ↓
FixedUpdate  60 Hz で移動、的、武器・命中判定を進める → SimState、TargetHit
                    ↓
PostUpdate   足元の位置と目の高さを補間し、カメラ、的と HUD を表示する
```

`HeadlessClientPlugins` は入力とシミュレーションを組み立てます。`ClientPlugins` はこれに描画とウィンドウ向けの処理を足します。1対1では `edge_shared::duel` が両方の入力を受けて結果を計算します。通信対戦では操作を固定刻みごとに中継へ送り、サーバーが処理した最後の連番より新しい入力だけを確定位置から再計算して自分の移動を予測します。命中・体力・得点は試合サーバーで確定します。

## 調整する数値の場所

| 項目 | 場所 |
| --- | --- |
| 移動・ジャンプ・プレイヤーの箱 | [shared/src/movement.rs](../shared/src/movement.rs) の `MoveTuning::DEFAULT` |
| 立ち・しゃがみの目の高さと変化速度 | `MoveTuning::DEFAULT` の `standing_eye_height`、`crouching_eye_height`、`eye_height_speed`（既定 6.0 m/s） |
| 連射・弾数・反動・リロード | [weapon.rs](src/weapon.rs) の `WeaponSpec::KESTREL` |
| 的の体力・復活と明滅時間 | [target.rs](src/target.rs) の `TARGET_HEALTH`、`RESPAWN_SECONDS`、`FLASH_SECONDS` |
| プリセット・影・視点・ウィンドウ | [settings.rs](src/settings.rs) の `GraphicsSettings::from_preset`、`apply_shadows`、`ControlSettings::default`、`GraphicsSettings::window` |
| GLB のパスと箱の寸法・配置 | [map.rs](src/map.rs) の `glb_path` と `MapDef::practice`、[対戦地区](../shared/src/duel/basin.rs) の `Arena::site` と `PropKind::local_bounds` |

## GPU のある PC での確認項目

- [ ] CPU 戦と画面分割で得点と復活を確認する。分割中のウィンドウのリサイズ、左右の照準、ポーズ、リトライ、ソロへの切り替えも試す。
- [ ] P2 のキーとゲームパッドで移動・視点・射撃を確認する。
- [ ] タイトル、ソロ、結果、再挑戦、交代戦と設定の保存が動く。起動時の値は `settings.rs`、初期位置は `map.rs` の `MapDef::practice`。
- [ ] 小物の GLB が表示され、向きと大きさが正しい。`map.rs` のパス表と配置を参照。
- [ ] `--debug-collision` で箱の線と見た目が合う。`map.rs` の `PropKind::local_bounds`、`PropDef::aabb`、`spawn_collision_lines`。
- [ ] 歩き、ダッシュ、しゃがみの速さと、入力を離したときの止まり方が自然。`MoveTuning::DEFAULT` の速度、加速度、摩擦。
- [ ] ジャンプの高さと滞空時間、左のブロックから床の木箱、ブロック上の木箱、コンテナへ上れること。`MoveTuning::DEFAULT` の `jump_speed`・`gravity` と `MapDef::practice` の配置。
- [ ] 梁をしゃがんでくぐれ、壁や小物の角に不自然に引っかからない。`MoveTuning::DEFAULT` の `crouching_height`・`standing_height`・`radius` と `MapDef::practice` の寸法。
- [ ] **KEY BINDINGS** でジャンプを F に変更し、タイトルの案内と試合中の入力が変わる。再起動しても設定が残り、Esc での取り消し、予約済みキーの拒否、既定値の復元も動く。
- [ ] **DUEL / NETWORK** で空の部屋名や無効な中継を訂正できること、Tab で欄を移動できること、参加失敗後に **EDIT ROOM** から変更できることを確認します。
- [ ] 視点の感度と上下の制限、開始時の捕捉、Esc での一時停止が正しい。`settings.rs` の `ControlSettings` と `input.rs` の `collect_input`・`sync_cursor_window`。
- [ ] 射撃の連射速度、反動と復帰、リロード、ヒットマーカーと的の反応が適切。`WeaponSpec::KESTREL`、`target.rs` の体力・復活と明滅時間、`hud.rs` の `HIT_MARKER_SECONDS`。
- [ ] HUD の位置と文字が読みやすい。`hud.rs` の `spawn_hud` に位置・余白・文字サイズがある。
- [ ] 1対1で得点すると右上に残り時間と得点の履歴が新しい順に3件まで表示され、結果画面でも確認できること。再戦時に前の試合の記録は残りません。
- [ ] 影を `off`・`low`・`high` で比較し、練習場で `--view-distance 10` を使うと遠い小物が消える。対戦に切り替えると遠い小物も見える。`settings.rs` の `apply_shadows` と `map.rs` の `cull_props`。
- [ ] `--resolution-scale 0.5` と `1.0` で 3D の精細さが変わり、リサイズしても HUD が読みやすい。`settings.rs` の `scene_image_size`。
- [ ] `--fps-limit 30` と `0`、`--vsync true` と `false` を切り替えて測る。低スペック機でもリリースビルドで各プリセットの FPS を測る。`settings.rs` の `frame_wait`、`window`、`from_preset`。
- [ ] 60 Hz を超える画面で、移動としゃがみ切り替え時の目の高さがなめらかに見える。`player.rs` の `SIM_HZ`、`present_player`、`present_camera` と `MoveTuning::DEFAULT` の `eye_height_speed`。
- [ ] `--fullscreen` で枠なし全画面になり、表示と HUD が画面を追従する。`settings.rs` の `GraphicsSettings::window`。

## 配布ファイルと素材の再作成

リポジトリのルートで実行します。素材は同梱済みなので通常は再作成不要です。

```sh
cargo test --locked -p edge-client
cargo build --locked --release -p edge-client
python3 -m unittest discover -s tools/desktop -v
python3 tools/desktop/package.py target/release/edge-client edge-strike-linux.zip --smoke-test
```

GitHub Actions の「Desktop」を手動で実行すると、Windows と Linux のリリースビルドを作成します。実行結果の Artifacts にある `edge-strike-Windows.zip` または `edge-strike-Linux.zip` をダウンロードして一度展開します。公開やデプロイは行いません。

必要な素材とファイル形式を検査し、`--smoke-test` で ZIP の展開と実行ファイルの `--help` まで確認します。描画や音声は実機で上の確認項目を試してください。開発用ファイルは同梱しません。素材を追加した場合は `tools/desktop/package.py` の一覧も更新します。

`bash tools/maps/previews.sh` で 4 地区の背景画像をゲーム内で撮影できます。画面と 3D 描画環境が必要です。

`python3 tools/desktop/media.py` は FFmpeg でメニュー曲・試合終盤曲を変換し、波形と固定シードのノイズで効果音を合成します。元素材の生成条件は `assets/audio/` を参照してください。合成効果音に外部サンプルは使っていません。公開配布前に既存素材の利用条件と音を確認してください。

## 効果音

CPU の位置に応じた効果音、足音、着地音を再生します。画面分割では両者の操作音を同じ条件で再生します。調整方法や出典、同時再生数の上限は [音声の確認手順](../docs/sound.md) を参照してください。

## 既知の制限

- 段差を自動で乗り越える処理はありません。小物は Y 軸の 90 度単位で配置でき、当たり判定は軸に平行な箱です。
- 通信対戦は部屋名を共有して参加する試作です。公開中継や対戦相手の自動検索は含みません。
- 小物は 12 m・24 m で LOD を切り替えます。当たり判定の外部定義、ライトのベイク、動的解像度は未実装です。
