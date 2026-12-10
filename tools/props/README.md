# マップ用小物の生成と検査

リポジトリのルートで実行する。生成には Blender の Python モジュール `bpy` を使う（確認済みのバージョンは 5.3.1）。検査は Python の標準ライブラリだけで実行できる。

```sh
python3 -m pip install bpy pygltflib
python3 tools/props/generate_props.py --out assets/props --preview-dir assets/props/preview
python3 tools/props/validate.py --manifest assets/props/props.json --budgets tools/props/budgets.json
```

依存が導入済みならインストールは省略できる。画像が不要なら `--preview-dir` を省略する。検査に `--json <path>` を加えると、同じ判定と理由を JSON でも保存できる。

## 出力

| ファイル | 内容 |
| --- | --- |
| `assets/props/<name>_lod{0,1,2}.glb` | 6 種 × 3 段の計 18 ファイル。各ファイルの `Scene(0)` に 1 段分を収録 |
| `assets/props/props_set.glb` | 既存の配置で並べた LOD0 の一覧 |
| `assets/props/props.json` | 寸法、LOD、当たり判定の共有マニフェスト |
| `assets/props/preview/props_overview.png` | LOD0 の全体像 |
| `assets/props/preview/props_lod_compare.png` | 下表の順で上から 6 行、左から LOD0・LOD1・LOD2。倍率は行ごとに調整 |

PNG は Cycles の CPU レンダリングで 1280 × 720 px、48 サンプル、デノイズあり。プレビュー用の地面、照明、カメラは GLB の書き出しが終わってから追加する。PNG は目で形を確かめるためのもので、再現性（同じバイト列になること）の対象は GLB と `props.json` だけ。

## 小物ごとの LOD

| 小物 | LOD0 | LOD1 | LOD2 |
| --- | --- | --- | --- |
| `crate_wood` | 748。ベベル付きの木箱、枠、斜めの補強材 | 156。ベベルと斜めの補強材を省略 | 36。中央の木箱と上下の濃い帯 |
| `barrier_concrete` | 76。8 点断面を押し出してベベルを追加 | 28。同じ 8 点断面でベベルを省略 | 20。肩を残し、足元の折れ点を省いた 6 点断面 |
| `drum_metal` | 496。胴は 24 分割。縁、リブ、栓付き | 132。12 分割の胴と上下の縁 | 28。8 分割の円柱 1 本 |
| `sandbag_wall` | 3384。5 段の袋、ベベル 3 分割 | 792。ベベル 1 分割 | 216。ベベルなしの箱。全段で乱数の種を 7 に固定し、同じ袋の位置と回転を使用 |
| `wall_concrete` | 220。本体、基部、笠木、両端の柱にベベルを追加 | 60。ベベルを省略 | 48。笠木を本体にまとめ、基部と柱を残す |
| `container_steel` | 1204。波板、枠、金具、扉とロッド | 384。波板を間引き、枠と取っ手を残す | 24。本体と下枠の箱 2 個 |

## props.json

最上位に `version`（現在は 1）、`units`、`coordinate_system`、`origin`、`props` を置く。`props` は小物名をキーとする辞書で、各項目は `description`、LOD0 の外寸 `size`、`lods`、`colliders` を持つ。`lods` はレベル順の配列で、各要素に `level`、相対パス `file`、`triangles`、`materials`、`visibility_range` を記録する。小数値は小数第 4 位に丸め、UTF-8 と固定のキー順で出力する。

座標は Bevy / glTF の右手系で、+Y が上、-Z が前、原点は底面中央。寸法と座標はメートル、角度はラジアン。`size` は [幅, 高さ, 奥行き]。Blender の座標 (x, y, z) は (x, z, -y) に変換する。

| `shape` | フィールド | 使用箇所 |
| --- | --- | --- |
| `box` | `center`、`half_extents`、`rotation_y` | 木箱、土のう、コンテナは各 1 箱。壁は本体、基部、笠木、両柱を個別の箱にする |
| `cylinder` | `center`、`radius`、`half_height`（Y 軸） | ドラム缶 |
| `convex_hull` | `points`（3 成分の座標の配列） | バリア。断面 8 点 × 両端の 16 頂点を、肩の凹みを保つため上下 2 つの凸包で使用する。分割面の 4 頂点を共有 |

`visibility_range` の `start_margin` と `end_margin` は距離の上下限ペア。基準値は LOD0 が [0, 0] → [18, 22]、LOD1 が [18, 22] → [45, 55]、LOD2 が [45, 55] → [400, 420]。各距離に `max(1, LOD0 の最長辺 / 2.5 m)` を掛け、壁やコンテナは外寸に比例して遠くまで詳細な LOD を使う。

## 検査と上限

`budgets.json` の `props` 区分を生成と検査で共用する。`weapons` 区分は武器（`assets/weapons/weapons.json`）の検査に使う。詳しくは `tools/weapons/README.md`。

| 項目 | 上限 |
| --- | --- |
| LOD0 | 4,000 三角形 |
| LOD1 | 1,500 三角形かつ LOD0 の 60% 以下。LOD0 が 100 三角形未満なら比率を免除 |
| LOD2 | 300 三角形かつ LOD1 以下 |
| マテリアル | GLB ごとに 3 個 |

- GLB 2 のヘッダーとチャンク、アクセサーの範囲と有限性、インデックス、`POSITION` の極値、三角形モードを検査する。
- 実際の三角形数と使用マテリアル数を、マニフェストの記載および上限と比較する。LOD1 では三角形数が減っていること、LOD2 では増えていないことを確認する。
- `Scene(0)` のノード階層の変換を掛けた寸法を `size` と、境界を LOD0 と照合する。許容差は 3 cm。小物の底面の高さは 0 ± 1 cm、X・Z の中央は 0 ± 2 cm。
- 法線の長さは 1 ± 0.01。頂点法線の平均と巻き順から求めた法線の内積は正とし、メッシュの符号付き体積も正とする。縮退三角形を数え、1% を超えた場合は失敗にする。
- 当たり判定の形式と、LOD0 の境界との差が 3 cm 以内かを検査する。土のうの外接箱は全体を内包する場合も許容する。
- 必須拡張、未対応の圧縮、量子化、マテリアルのバリアントを検査する。
- マニフェストに列挙した GLB ごとに OK / NG を 1 行表示し、NG があれば終了コード 1 を返す。

## 上限の根拠

現在の値は**仮の値**で、低スペック PC（内蔵 GPU）でも快適に動かすという目標から逆算した。Bevy の画面での計測はまだ行っていない（クラウドでは画面を出せない）。レーン C がローカル PC で計測したら見直す。

考え方：

- 1 フレームに描く小物の三角形を、合計 **30 万以下**に抑えることを仮の目標にする。Unity の公式マニュアルは目安として「モバイルは 10 万頂点以下、PC は数百万頂点でも問題ない」とし、低スペック PC の GPU は開発機よりずっと遅いと注意している。内蔵 GPU の PC はこの 2 つの間にあると見て、モバイル寄りの値を採った。
- 画面に 150 個の小物が映る最悪の場合を想定する：近く（LOD0）20 個 × 4,000 = 8 万、中距離（LOD1）50 個 × 1,500 = 7.5 万、遠く（LOD2）80 個 × 300 = 2.4 万。合計 約 18 万で、30 万の目標に収まる。
- 実際の小物は上限よりかなり少ない（LOD0 の最大は土のう壁の 3,384、LOD2 の最大は 216）。上限は、今後 Meshy / Tripo 製の小物を受け入れるときの検品基準としても使う。
- マテリアル数の上限 3 は、マテリアル 1 つが描画の 1 単位（プリミティブ）になるため。数を抑えるほどまとめて描きやすい。
- LOD を付けるかどうかは、Valve の開発者 Wiki が言うとおり「計測して効果があるときだけ」が原則。barrier（76 三角形）のように元が軽い小物は LOD の効果が小さいので、計測の結果しだいで LOD1・LOD2 を外してよい。

出典（いずれも 2026-12-10 確認）

- [Unity マニュアル「Optimizing graphics performance」](https://docs.unity3d.com/2019.2/Documentation/Manual/OptimizingGraphicsPerformance.html)
- [Valve Developer Community「LOD Models」](https://developer.valvesoftware.com/wiki/LOD_Models)

## Bevy での LOD の使い方と出典

Bevy 0.20.1 の公式例では、高ポリ版と低ポリ版を別々の glTF ファイルから `Scene(0)` として読み込む。glTF には可視範囲を指定する仕組みがないため、生成された `Mesh3d` エンティティごとに `VisibilityRange` を追加する。範囲は親から子へ伝播しない。LOD ごとにファイルを分けておけば、各シーンの配下にある全メッシュへ、そのシーンの `start_margin` と `end_margin` を一律に設定できる。[Bevy 0.20.1 の公式例](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/3d/visibility_range.rs)（2026-12-10 確認）

確認したソース（crates.io の 0.20.1。2026-12-10 確認）

- `bevy_camera-0.20.1/src/visibility/range.rs`：`VisibilityRange { start_margin: Range<f32>, end_margin: Range<f32>, use_aabb: bool }`。ドキュメントコメントに「上位 LOD の `end_margin` と、次の LOD の `start_margin` を同じにする」「`VisibilityRange` は子に自動では伝わらないので、LOD に含める各エンティティに付ける」とある。`props.json` の `visibility_range` はこの決まりに合わせてある。
- `bevy-0.20.1/examples/3d/visibility_range.rs`：`bevy::camera::visibility::VisibilityRange` を使い、`GltfAssetLabel::Scene(0).from_asset(...)` で読んだ 2 つのファイルを `WorldAssetRoot` として置き、`Added<Mesh3d>` のエンティティから親をたどってどちらのモデルかを見分け、`VisibilityRange` を挿入している。
- `use_aabb` は `false` にする。LOD ごとにバウンディングボックスが少し違うので、原点（底面の中心）からの距離で切り替えるほうが、LOD 間で切り替え位置が揃う（上記ソースのコメントも、クロスフェードするなら `false` を勧めている）。

クライアント（レーン C）での組み込みの流れ：

1. `props.json` を読み、小物 1 個につき親エンティティを 1 つ作る（位置と向きはここに持たせる）。
2. その子として、LOD ごとに `WorldAssetRoot(asset_server.load(GltfAssetLabel::Scene(0).from_asset("props/<file>")))` と、どの LOD かを示す目印のコンポーネントを置く。
3. `Added<Mesh3d>` を見る system で、親をたどって目印を見つけ、`props.json` の `visibility_range` から作った `VisibilityRange` をメッシュのエンティティに付ける。
4. 当たり判定は GLB ではなく `props.json` の `colliders` から作る（サーバーも同じ JSON を読む）。

**未確認**：生成した GLB を Bevy で実際に表示する確認はしていない（このレーンでは Rust のクレートを変えられず、クラウドでは画面を出せない）。代わりに、(a) `validate.py`、(b) Khronos の glTF Validator（npm の `gltf-validator` 2.0.0-dev.3.10 で全 GLB がエラー 0・警告 0。武器の空ノードに情報レベルの `NODE_EMPTY` が出るだけ）で確かめた。Bevy の glTF 読み込みが対応していない拡張（`KHR_draco_mesh_compression`、`KHR_mesh_quantization`、`KHR_materials_variants`。`bevy_gltf-0.20.1/src/lib.rs` の対応表による）は使っていない。

## 再現性の確かめ方

```sh
sha256sum assets/props/*.glb assets/props/props.json > /tmp/before.txt
python3 tools/props/generate_props.py --out assets/props
sha256sum assets/props/*.glb assets/props/props.json | diff /tmp/before.txt - && echo 一致
```

乱数を使うのは土のう壁だけで、種は 7 に固定している。bpy のバージョンが変わるとバイト列が変わることがある（確認したのは 5.3.1）。
