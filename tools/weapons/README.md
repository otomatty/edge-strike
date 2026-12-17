# 武器の生成

リポジトリのルートで実行する。GLB と PNG の生成には `bpy`（確認したのは 5.3.1）を使う。検査は Python 標準ライブラリで実行できる。

```sh
python3 -m pip install bpy pygltflib
python3 tools/weapons/generate_weapons.py --out assets/weapons --preview-dir assets/weapons/preview
python3 tools/props/validate.py --manifest assets/weapons/weapons.json --budgets tools/props/budgets.json
python3 tools/props/validate.py --manifest assets/props/props.json --budgets tools/props/budgets.json
```

`--preview-dir` の指定で、Cycles の CPU レンダリングを行う。解像度は 1280×720、サンプル数は 48、デノイズあり。GLB と JSON だけを生成する場合は、このオプションを省略する。

## 出力

| ファイル | 内容 |
|---|---|
| `ar_kite_lod0.glb`、`ar_kite_lod1.glb` | 橙色、六角断面のシュラウド、開口のある固定ストック |
| `smg_moth_lod0.glb`、`smg_moth_lod1.glb` | 青緑、前傾の弾倉、照準台を兼ねるブリッジ |
| `pistol_wren_lod0.glb`、`pistol_wren_lod1.glb` | 黄、前端を斜めに落としたスライド、後傾の握り |
| `weapons.json` | モデルの寸法・境界、LOD、ソケットと可動部の情報 |
| `preview/weapons_overview.png` | 右側面。上から Kite、Moth、Wren の順で同じ縮尺 |
| `preview/weapons_lod_compare.png` | 右斜め前からの比較。左が LOD0、右が LOD1。Wren は両方を同じ倍率で拡大 |
| `preview/weapon_ar_kite_fp.png`、`preview/weapon_smg_moth_fp.png`、`preview/weapon_pistol_wren_fp.png` | 左後方から銃口方向を見た一人称確認用の画像 |

LOD0 は一人称用で、面取りや握りの段、ピン、溝を含む。LOD1 は三人称用で、同じ輪郭をベベルのない低分割の形状で表す。材質はベース色、ざらつき、金属度で表現する。

## 座標とノード

原点は握りの上端付近にある手の中心。単位はメートル。Bevy と glTF では +X が右、+Y が上、−Z が銃口方向。Blender では +Y を銃口方向、+Z を上にして組み立てる。Y-up の glTF 書き出しで Blender の `(x, y, z)` が glTF の `(x, z, -y)` になる。

各 GLB の本体ノードは `<id>_lod0` または `<id>_lod1`。本体直下に、差し込み口を原点とする `magazine` メッシュと、基準位置から前後に動かす `bolt`（Kite、Moth）または `slide`（Wren）メッシュがある。次のソケットも本体直下にあり、単位回転の空ノードとして書き出す。

| ノード名 | 位置 |
|---|---|
| `socket_muzzle` | 銃口先端の中心 |
| `socket_ejection` | 右側の排莢口中央 |
| `socket_sight_rear`、`socket_sight_front` | 後ろと前の照準線上 |
| `socket_magazine` | 弾倉の差し込み口 |
| `socket_grip_support` | 添える手の位置。Wren では握りの前側下部 |

## マニフェスト

`version` は 1、`units` は `meters`、`coordinate_system` は Bevy と glTF の軸、`origin` は `grip`。 `weapons` のキーは武器 ID。各項目には日本語の `description`、用途を示す `role`、`size`（幅・高さ・全長）、LOD0 の `bounds.min` と `bounds.max` を記録する。

`lods` の各項目は `level`、`file`、`triangles`、`materials`、`use` を持つ。 `sockets` はノード名から `socket_` を除いたキーで位置を保持する。 `ejection` は `position` と、右上を向く単位ベクトル `direction` を持つ。 `nodes` は LOD0 の本体名と両 LOD に共通する可動部名の配列。座標と寸法は X・Y・Z 順で、小数点以下 4 桁に固定する。

## 検査

生成時に GLB の JSON チャンクを読み直し、POSITION アクセサーの境界と銃口ソケットの位置を照合する。検査コマンドは実データの境界・法線・巻き順・縮退、プリミティブごとの符号付き体積、マニフェストの三角形数と材質数も確認する。

- LOD0 は 12,000 三角形以下。LOD1 は 1,500 三角形以下かつ LOD0 の 40% 以下。各 LOD の材質は 4 種以下。
- 境界はマニフェストと各軸 2 mm 以内、LOD0 と LOD1 の差は各軸 1 cm 以内。原点と境界の距離は 5 cm 以内、X 方向の境界中心は原点から 1.5 cm 以内。
- 銃口ソケットは最も −Z 側のノードで、メッシュ前端と Z 方向に 5 mm 以内、X の絶対値は 1 mm 未満。
- ソケットの階層、単位回転、マニフェストとの位置差 1 mm 以内を確認する。照準線の前後は X の差 1 mm 以内、Y の差 3 mm 以内で、前が −Z 側。弾倉メッシュの原点と差し込み口も照合する。

## 独自デザインの方針

構成要素は架空のゲーム用として組み合わせ、輪郭、比率、面の折れ方、差し色を武器ごとに決める。既存作品や実在製品の固有形状、名前、刻印は参照元にしない。

## 上限の根拠

現在の値は**仮の値**。Bevy の画面での計測はまだ行っていない。

- LOD0（一人称）12,000 三角形：一人称の武器は常に画面の手前に大きく映り、同時に描くのは 1 丁だけなので、小物より多く割り当てる。Unreal Engine の公式フォーラムでは、一人称・三人称のキャラクターや武器の目安として 10,000〜15,000 三角形が挙げられている（公式の基準ではなく、利用者の経験則）。その範囲の中ほどを採った。
- LOD1（三人称）1,500 三角形：仮の対戦人数 4 対 4（issue #1）では、他のプレイヤーの武器が最大 7 丁映る。7 × 1,500 = 約 1 万で、自分の武器 1 丁ぶんに収まる。実際の LOD1 は 448〜588。
- マテリアル 4：金属、ポリマー、暗い金属、差し色の 4 種。
- 小物を含む全体の目標（1 フレーム 30 万三角形）と出典は `tools/props/README.md` の「上限の根拠」を参照。

出典（2026-12-10 確認）

- [Unreal Engine Forums「Recommended poly count for player models and weapons」](https://forums.unrealengine.com/t/recommended-poly-count-for-player-models-and-weapons/7497)

## 一人称画面の外装

ゲーム内の VK-7 には Kite の LOD0 と[外装の描画処理](../../client/src/livery.rs)を使う。色、法線と質感は手続き的に生成する。Blender、外部の画像、フォント、生成サービスは不要。リポジトリのルートで次の手順を実行する。

```sh
python3 -m pip install -r tools/maps/harbor/requirements.txt
python3 -B tools/weapons/kite_finish.py
cargo test --locked -p edge-client --lib livery
python3 -B -m unittest discover -s tools/desktop -v
```

「潮目」は港の波を重ねた青緑の塗装。銅色の象嵌、白い斜体のマーク、布の綾織りを一枚のアトラスに配置する。塗膜の欠けを高さと材質に反映し、くぼみは暗く、露出した金属では反射が強くなるようにしている。

`assets/textures/kite` に KTX2 を2組出力する。色は sRGB、法線は線形 RG8、遮蔽・粗さ・金属度（ORM）は線形 RGBA8。乱数の種を固定し、1,024 角の組は 2,048 角を線形空間で縮小して作る。GPU に渡す画素データは全ミップを含む概算。

| 設定 | 解像度 | 読み込む画像 | ミップ段 | 画素データ |
| --- | --- | --- | ---: | ---: |
| Low | 1,024 × 1,024 | 色のみ | 11 | 約 5.33 MiB |
| Medium | 1,024 × 1,024 | 色・法線・ORM | 11 | 約 13.33 MiB |
| High | 2,048 × 2,048 | `_high` の色・法線・ORM | 12 | 約 53.33 MiB |

- High でだけ透明な上塗りによる二重の反射を有効にする。銘板の補助光には色と同じ画像を使い、紋章の頂点色には影響させない。
- 元の GLB と同じ座標系で、読み込み時に側面と上面の UV と接線を割り当てる。模様の継ぎ目や角を保つため、位置、法線、UV、接線などの全属性が一致した頂点だけをインデックスで共有する。
- 上面の飾り帯と立体の紋章は1メッシュにまとめ、一人称モデルの表示に連動させる。カメラ用のモデルは地面に影を落とさない。
- 立体の装飾は132三角形。元の11,676三角形と合わせて11,808三角形で、材質は3種類。元の GLB の形状と操作や判定のデータは変更しない。
- 練習場で開始位置の屋根の下と日なたを行き来し、側面の文字、青い金属面、オレンジ色のラインの見え方を比べる。画面分割では元のモデルと一緒に装飾も隠れる。

## 未確認の点

- 上記の Kite 以外のモデルはゲーム内の表示を未確認。
- 空のノード（`socket_*`）は Bevy では `Name` と `Transform` だけを持つエンティティになる想定（`bevy_gltf-0.20.1/src/loader/mod.rs` でノード名を `Name` として挿入している）。名前で探して使う。うまくいかない場合は、同じ位置が `weapons.json` の `sockets` にある。
- 三人称の LOD0 → LOD1 の切り替えは距離ではなく用途（自分の武器か、他人の武器か）で分ける想定なので、`visibility_range` は入れていない。
- PNG は目で確かめるためのもので、再現性の対象は GLB と `weapons.json` だけ。

### Moth と Wren の外装

`python3 -B tools/weapons/compact_finish.py` で短機関銃 MT-9 と拳銃 WR-2 の色、法線、ORM を一括生成する。2挺の側面、上面、握りの織り目を 1024 × 1024 の同じアトラスにまとめた。腕や弾倉が動いても文字がずれないよう、可動部のローカル座標で投影する。Low では色だけを読み込む。
