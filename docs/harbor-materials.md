# 港のマップの材質と照明

[練習場と船溜まり](../client/README.md)の両方で同じ5種類の材質を使う。船溜まりの配置は引き続き [共有データ](../shared/src/duel/basin/layout.rs) から読み込む。表示用の模様、背景の倉庫やクレーン、練習場の吊り索に当たり判定はない。

## 確認する場所

- 練習場で木箱に近づくと、板の境目、木目、節が見える。打ち放しの壁では目地、型枠の穴、雨だれが縦に並ぶ。
- 船溜まりの正面で視点を動かすと、同じ床でも水たまりと乾いた部分で反射のぼけ方が変わる。反射には空と地平線を使う。周囲のプレイヤーやコンテナは映らない。
- コンテナ両面の記号と警戒帯は本体の子要素にしている。描画距離の境界や、小物の精細度が変わる 12 m と 24 m の前後で表示を確認できる。
- 左右のクレーンの番号、両陣地の青とオレンジ、中央の建物の 01 と 02 は方向を見分ける目印。画面分割では両カメラが同じ空、霧と環境光を使う。

## 構成と負荷

| 起動オプション | 各材質で読むもの | 色の異方性フィルタ | 追加画像数 | 展開後の画素データ |
| --- | --- | ---: | ---: | ---: |
| `--preset low` | 色 | 1 | 9 | 約 27.5 MiB |
| `--preset medium`（既定） | 色、法線、ORM | 2 | 19 | 約 54.8 MiB |
| `--preset high` | 色、法線、ORM | 4 | 19 | 約 54.8 MiB |

全設定で空、拡散光、鏡面反射、番号や排水口のアトラスを共用する。表は追加分の全ミップ段とキューブの全6面を RGBA8 で集計した値。メッシュ、フレームバッファ、ドライバーの割り当ては含まない。配布に使う KTX2 の合計は約 19.2 MB。Zstandard はファイルの圧縮に使い、読み込み時に展開する。

- [材質](../client/src/map/material.rs)は Bevy の `StandardMaterial` を使う。色は sRGB。法線と ORM は線形で、R が遮蔽、G が粗さ、B が金属度。遮蔽と粗さ・金属度には同じ画像ハンドルを渡す。塗装の下で露出した鋼と錆びた箇所で粗さと金属度を変える。
- [面の投影](../client/src/map/texture.rs)では最も正面に近い軸を選び、面の長さに合わせて UV と接線を作る。舗装は 6 m、岸壁は 4 m で繰り返す。既存の小物の GLB には UV がないため、読み込み時に共有メッシュごとに一度だけ生成する。
- 床の細かい凹凸は法線マップで表し、約 1 m の格子に頂点色で広い色むらと足元の陰影を付ける。床は練習場が 4,480 三角形、船溜まりが 2,048 三角形。物体からの影は受けるが、床の下は見えないため床自体はシャドウマップに描かない。
- [番号と排水口](../client/src/map/marks.rs)は一枚のアトラスから面を切り出す。斜めから見た番号の細い線を残すため、色と同じ異方性フィルタを使い、アルファマスクのしきい値を 0.36 にした。[背景](../client/src/map/scenery.rs)の桁や倉庫は同じ材質ごとにまとめる。
- [環境光](../tools/maps/harbor/sky.py)は雲と空の方向関数を共用する。各面 512 px の空、16 px の拡散光、128 px から粗さに応じて小さくなる鏡面反射を事前計算する。立体角で重み付けした半球積分と GGX の近似を使う。光源は固定で、動的な間接光の再計算はしない。

## 素材を再生成する

すべて固定シードと数式で作ったオリジナル素材。外部の画像、フォント、生成 API、鍵は使用しない。ゲームを遊ぶときに Python は不要。生成に使った環境は Linux x86-64、CPython 3.12.14。

リポジトリのルートで次を実行すると、`assets/textures/harbor/` の19ファイルを更新する。

```sh
python3 -m venv /tmp/edge-harbor-tools
/tmp/edge-harbor-tools/bin/python -m pip install -r tools/maps/harbor/requirements.txt
/tmp/edge-harbor-tools/bin/python -B tools/maps/harbor/surfaces.py
/tmp/edge-harbor-tools/bin/python -B tools/maps/harbor/sky.py
/tmp/edge-harbor-tools/bin/python -B tools/maps/harbor/marks.py
git diff --stat -- assets/textures/harbor
cargo test --locked -p edge-client --lib map::
python3 -B -m unittest discover -s tools/desktop -v
```

[KTX2 の書き出し](../tools/maps/harbor/ktx.py)では色を線形空間で縮小し、法線は各段で正規化する。テストは Bevy によるデコード、ミップの段数、面数、色空間、UV と接線、寸法、配布対象の過不足と切り詰めを確認する。

## この規模で次に検討する手法

1. **ライトマップと照度ボリューム**。静止した床や壁への光の回り込みを焼き込み、移動する物体には周囲の間接光を補間する。固定時刻の小規模な港では最初の候補。ライトマップ用 UV と、既存の環境光との二重加算に注意する。
2. **クラスタ化デカール**。継ぎ目をまたぐ油汚れや水際の跡などを3D形状に投影する。現在の番号などは平面への貼り付けで足りる。重なりが増える場合は描画時間を比べる。
3. **動的な間接光**。照明や遮蔽物が動く場合はプローブを更新する DDGI や、Bevy Solari のレイトレーシングを比較する。Solari では隣の画素や過去のフレームで計算した光路のサンプルを再利用する ReSTIR も選べる。既定では無効で、対象 GPU と分割画面での負荷の実測が前提。
4. **メッシュレットと階層 LOD**。高密度なスキャンモデルを大量に置く場合に、画面に必要な細かさと可視範囲を小さな単位で選ぶ。RTX Mega Geometry には選択した三角形のまとまりを必要に応じて GPU メモリに読み込む実装例もある。Bevy 0.20.1 のメッシュレット描画は実験段階。現在の箱形の構造物では材質単位の結合を優先する。
5. **階層型 3D Gaussian Splatting**。撮影した実在の港を広い遠景として再構成する選択肢。撮影権利の確認、視点による欠けの対策、衝突や遮蔽に使う形状の用意が必要になる。
6. **ニューラルテクスチャ圧縮**。RTX NTC などは相関のある材質チャンネルをまとめて圧縮できる。追加のデコーダーと対応環境の検証が必要。現状の5材質なら通常の KTX2 配布で扱いやすい。

## 参照先

2026年12月14〜15日 UTC に確認。

- [Bevy 0.20.1 StandardMaterial](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_pbr/src/pbr_material.rs)・[glTF 2.0](https://github.com/KhronosGroup/glTF/blob/main/specification/2.0/Specification.adoc)・[KTX 2.0](https://github.com/KhronosGroup/KTX-Specification/blob/main/ktxspec.adoc)
- [Khronos glTF IBL Sampler](https://github.com/KhronosGroup/glTF-IBL-Sampler)・[Bevy の環境光の積分](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_pbr/src/light_probe/environment_filter.wesl)・[描画時の参照](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_pbr/src/light_probe/environment_map.wesl)
- Bevy の実装例 [ライトマップ](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/3d/lightmaps.rs)・[照度ボリューム](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/3d/irradiance_volumes.rs)・[デカール](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/3d/clustered_decals.rs)・[メッシュレット](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/3d/meshlet.rs)・[Solari](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/3d/solari.rs)
- [NVIDIA RTXGI DDGI](https://github.com/NVIDIAGameWorks/RTXGI-DDGI)・[Solari の ReSTIR 設定](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_solari/src/realtime/mod.rs)・[RTX Mega Geometry 2.2.1](https://github.com/NVIDIA-RTX/RTXMG/releases/tag/v2.2.1)
- [階層型 3D Gaussian Splatting の論文著者による実装](https://github.com/graphdeco-inria/hierarchical-3d-gaussians)・[NVIDIA RTX NTC 0.10.1 ベータ版](https://github.com/NVIDIA-RTX/RTXNTC/releases/tag/v0.10.1-beta)
