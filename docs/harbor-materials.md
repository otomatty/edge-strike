# 港のマップの材質と照明

[練習場と船溜まり](../client/README.md)の両方で同じ6種類の材質を使う。船溜まりの配置は引き続き [共有データ](../shared/src/duel/basin/layout.rs) から読み込む。表示用の模様、背景の倉庫やクレーン、練習場の吊り索に当たり判定はない。

## 確認する場所

- 練習場で木箱に近づくと、板の境目、木目、節が見える。打ち放しの壁では目地、型枠の穴、雨だれが縦に並ぶ。
- 船溜まりの正面で視点を動かすと、同じ床でも水たまりと乾いた部分で反射のぼけ方が変わる。反射には空と地平線を使う。周囲のプレイヤーやコンテナは映らない。
- コンテナ両面の記号と警戒帯は本体の子要素にしている。描画距離の境界や、小物の精細度が変わる 12 m と 24 m の前後で表示を確認できる。
- 中央の管制棟は上に向かって広がる展望室と屋上の標識灯が目印。外側の回廊には白い天井灯と足元の色帯がある。
- 左右のクレーンの番号、両陣地の青とオレンジ、中央の建物の 01 と 02 は方向を見分ける目印。画面分割では両カメラが同じ空、霧と環境光を使う。

## 構成と負荷

| 起動オプション | 各材質で読むもの | 色の異方性フィルタ | 追加画像数 | 展開後の画素データ |
| --- | --- | ---: | ---: | ---: |
| `--preset low` | 色 | 1 | 9 | 約 22.3 MiB |
| `--preset medium`（既定） | 色、法線、ORM | 2 | 22 | 約 52.8 MiB |
| `--preset high` | 色、法線、ORM | 4 | 22 | 約 52.8 MiB |

表は港用の KTX2 に入る全ミップ段とキューブの全6面を RG8 または RGBA8 で集計した値。メッシュ、フレームバッファ、ドライバーの割り当ては含まない。配布する22ファイルの合計は約 19.3 MB。Zstandard はファイルの圧縮に使い、読み込み時に展開する。

- [材質](../client/src/map/material.rs)は Bevy の `StandardMaterial` で表す。色は sRGB。法線と ORM は線形で、R が遮蔽、G が粗さ、B が金属度。法線は XY を保存して Z を描画時に復元する。Bevy が RG8 を粗さと金属度として読むため、ORM は全材質で RGBA8 を使う。舗装、岸壁、麻布の金属度は全ミップ段で 0 に固定する。遮蔽と粗さ・金属度には同じ画像ハンドルを渡す。
- [面の投影](../client/src/map/texture.rs)では面の向きと長さから UV と接線を作る。舗装は 6 m、岸壁は 4 m で繰り返す。小物の GLB には UV がないため、読み込み時に共有メッシュごとに一度だけ生成する。コンテナの鋼板のうねりは実寸 20 cm 周期。遠距離で形状を簡略化しても溝が残る。
- 小物の UV を面ごとに投影し終えたら、全属性が一致する頂点をインデックスで共有する。位置が同じでも法線や接線が違う角、模様の継ぎ目では別々の頂点を残す。
- Medium と High は両方の [3D カメラ](../client/src/duel/view.rs)で `DepthPrepass` を使う。奥行きを先に描くと、荷物や壁の後ろにある面の質感を計算する回数が減る。一方で頂点をもう一度処理し、深度画像をコピーするため、色だけを読む Low では省く。
- 床の細かい凹凸は法線マップで表し、大きな色むらを約 2 m の格子の頂点色で付ける。床本体は練習場が 2,016 三角形、船溜まりが 1,344 三角形。床は影を受けるが、床自体はシャドウマップに描かない。
- [建物の外装](../client/src/map/architecture.rs)は当たり判定用の箱の寸法から、角を落とした断面を高さごとにつなぐ。起動時に塗装鋼板、反射ガラス、発光部、防護窓、表示の5メッシュにまとめ、配置ごとに切り替える。面取り、窓の傾き、屋上の設備と桁の筋交いは表示用。照明の帯には光源を追加しない。
- 海側の壁には桟と透明な防護窓を設ける。窓の範囲も含めて外壁全体が移動の境界になる。両配置で共通の[水面](../client/src/map/quay.rs)には岸際ほど細かい格子を使い、緩い波の法線と港の環境マップで空を反射させる。水面と係留船は静止しており、別のカメラからの描画は行わない。
- [足元の影](../client/src/map/contact.rs)は地面に接する部材の周囲だけに濃淡を付ける。1か所あたり32頂点、48三角形で、動的な影を無効にしても残る。小物の影は本体の表示、回転、描画距離に従い、同じ種類の全 LOD で形状を共用する。
- [シャッター、番号、排水口](../client/src/map/marks.rs)には共通のアトラスを使う。[背景](../client/src/map/scenery.rs)は港の前後に分けて視野の外を除外する。遠景の倉庫とクレーンは起動時に面ごとの陰影を計算し、描画時は鋼板の色と霧を重ねる。
- [空と環境光](../tools/maps/harbor/sky.py)は同じ立体格子で雲の濃淡と日陰を計算する。空は各面 512 px、拡散光は 16 px、鏡面反射は 256 px から粗さに応じて縮小する。立体角で重み付けした半球積分と GGX の近似を使い、事前に生成する。Low は空に鏡面反射の最大解像度の面を兼用する。
- [描画先](../client/src/settings.rs)は視点ごとに分ける。分割時は左右合わせて通常の1画面分の画素数を使う。輪郭処理は 3D 画像だけに FXAA を適用し、HUD はウィンドウ解像度で重ねる。ホームやポーズ画面では 3D カメラを停止する。ローカルプレイの開始時は描画準備中に LOADING を表示し、準備が終わってから試合の時計を進める。

## 素材を再生成する

すべて固定シードと数式で作ったオリジナル素材。外部の画像、フォント、生成 API、鍵は使用しない。ゲームを遊ぶときに Python は不要。生成に使った環境は Linux x86-64、CPython 3.12.14。

リポジトリのルートで次を実行すると、`assets/textures/harbor/` の22ファイルを更新する。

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

[KTX2 の書き出し](../tools/maps/harbor/ktx.py)では色を線形空間で縮小し、法線は各段で正規化する。縮小で失われた凹凸の分散を粗さに加え、遠くの光沢がちらつくのを抑える。テストでは Bevy によるデコード、ミップの段数、面数、色空間、法線の復元範囲、画素データ量、UV と接線、寸法、配布対象の過不足と切り詰めを確認する。

## この規模で次に検討する手法

1. **ライトマップと照度ボリューム**。静止した床や壁への光の回り込みを焼き込み、移動する物体には周囲の間接光を補間する。固定時刻の小規模な港では最初の候補。ライトマップ用 UV と、既存の環境光との二重加算に注意する。
2. **クラスタ化デカール**。継ぎ目をまたぐ油汚れや水際の跡などを3D形状に投影する。現在の番号などは平面への貼り付けで足りる。重なりが増える場合は描画時間を比べる。
3. **動的な間接光**。照明や遮蔽物が動く場合はプローブを更新する DDGI や、Bevy Solari のレイトレーシングを比較する。Solari では隣の画素や過去のフレームで計算した光路のサンプルを再利用する ReSTIR も選べる。既定では無効で、対象 GPU と分割画面での負荷の実測が前提。
4. **メッシュレットと階層 LOD**。高密度なスキャンモデルを大量に置く場合に、画面に必要な細かさと可視範囲を小さな単位で選ぶ。RTX Mega Geometry には選択した三角形のまとまりを必要に応じて GPU メモリに読み込む実装例もある。Bevy 0.20.1 のメッシュレット描画は実験段階。現在の箱形の構造物では材質単位の結合を優先する。
5. **階層型 3D Gaussian Splatting**。撮影した実在の港を広い遠景として再構成する選択肢。撮影権利の確認、視点による欠けの対策、衝突や遮蔽に使う形状の用意が必要になる。
6. **ニューラルテクスチャ圧縮**。RTX NTC などは相関のある材質チャンネルをまとめて圧縮できる。追加のデコーダーと対応環境の検証が必要。現状の6材質なら通常の KTX2 配布で扱いやすい。

## 参照先

2026年12月14〜15日 UTC に確認。

- [Bevy 0.20.1 StandardMaterial](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_pbr/src/pbr_material.rs)・[glTF 2.0](https://github.com/KhronosGroup/glTF/blob/main/specification/2.0/Specification.adoc)・[KTX 2.0](https://github.com/KhronosGroup/KTX-Specification/blob/main/ktxspec.adoc)
- Bevy 0.20.1 の[法線の復元](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_pbr/src/render/pbr_functions.wesl)・[材質のチャンネル配置](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_pbr/src/render/pbr_fragment.wesl)・[カメラのミップ設定](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_render/src/camera.rs)・[FXAA](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_anti_alias/src/fxaa/mod.rs)・[描画先への転送](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_core_pipeline/src/upscaling/node.rs)
- [Khronos glTF IBL Sampler](https://github.com/KhronosGroup/glTF-IBL-Sampler)・[Bevy の環境光の積分](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_pbr/src/light_probe/environment_filter.wesl)・[描画時の参照](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_pbr/src/light_probe/environment_map.wesl)
- Bevy の実装例 [ライトマップ](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/3d/lightmaps.rs)・[照度ボリューム](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/3d/irradiance_volumes.rs)・[デカール](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/3d/clustered_decals.rs)・[メッシュレット](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/3d/meshlet.rs)・[Solari](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/3d/solari.rs)
- [NVIDIA RTXGI DDGI](https://github.com/NVIDIAGameWorks/RTXGI-DDGI)・[Solari の ReSTIR 設定](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_solari/src/realtime/mod.rs)・[RTX Mega Geometry 2.2.1](https://github.com/NVIDIA-RTX/RTXMG/releases/tag/v2.2.1)
- [階層型 3D Gaussian Splatting の論文著者による実装](https://github.com/graphdeco-inria/hierarchical-3d-gaussians)・[NVIDIA RTX NTC 0.10.1 ベータ版](https://github.com/NVIDIA-RTX/RTXNTC/releases/tag/v0.10.1-beta)
