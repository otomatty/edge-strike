# Gemini API での素材生成

画像、BGM、アナウンス音声を生成するスクリプトです。定義は [definitions/](definitions/) にあります。スクリプトは自分の場所からリポジトリのルートを求めるため、別のディレクトリから起動しても素材の出力先は同じです。

## 準備

Python 3 を使用します。画像生成に必要な Pillow は次のコマンドで導入できます。音楽と音声の生成には、`libvorbis` が使える `ffmpeg` と `ffprobe` をインストールし、`PATH` に追加してください。

```sh
python3 -m pip install -r tools/gemini/requirements.txt
```

実際に生成するときは、環境変数 `GEMINI_API_KEY` にキーを設定してください。通常のプロキシおよび証明書の設定（`HTTPS_PROXY`、`SSL_CERT_FILE`）が適用されます。一覧表示とドライランはキーや変換用の依存関係なしで実行できます。

## 対象の選択と生成

```sh
python3 tools/gemini/generate_images.py --list
python3 tools/gemini/generate_images.py --group key_visual --dry-run
python3 tools/gemini/generate_images.py --only kv_a_tidal_port
python3 tools/gemini/generate_music.py --all --dry-run
python3 tools/gemini/generate_speech.py --all --dry-run
```

- `--list` は定義の ID、状態、出力の有無と単価を表示します。
- `--only ID[,ID...]` は指定した素材を対象にします。`pending` も ID を指定すれば生成できます。
- `--group GROUP` と `--all` は既定で `ready` の素材を対象にします。`--include-pending` で `pending` も含めます。
- 既存ファイルは省略します。作り直すには `--force` を指定してください。
- `--dry-run` は実際に生成する対象と見積もりを表示します。`--max-cost USD`（既定 5.0）を超えた場合は呼び出し前に終了します。
- `--max-attempts N` の範囲は 1～3 で、既定は 2 です。再試行前は順に 5 秒、15 秒待ちます。
- `--definitions PATH` は別の定義を読み込みます。相対パスは起動時のディレクトリを基準にします。定義内の出力パスはリポジトリのルートが基準です。

終了コードは 0 が正常終了、1 が生成または記録の失敗、2 が引数・定義のエラーまたはキーの未設定、3 が費用上限超過です。費用は定義の単価を基にした概算です。

## 出力と記録

各素材と同じディレクトリに `<ファイル名>.meta.json` を書きます。送信内容、使用モデル、検査結果、出力ファイルの SHA-256 などを記録します。音声合成では変換前の WAV の測定結果も記録します。切り出した音楽の元音源は `.full.mp3` として残します。API 呼び出しごとの結果は `tools/gemini/generation_log.jsonl` に追記します。

定義と生成記録から画像・音声の一覧を作り直すには、次を実行します。画像一覧の確認欄は作り直すと未チェックに戻ります。

```sh
python3 tools/gemini/build_gallery.py
```

- 定義の最上位に任意の `decisions` 配列を置けます。`date`（`YYYY-MM-DD`）、`by`、`text` を持つ各決定を一覧の冒頭に表示します。
- 各素材の任意項目 `adoption` に `adopted` または `rejected` を指定すると、一覧のタイトルに採否を表示します。生成対象の選択には影響しません。

## テスト

```sh
python3 -m unittest discover -s tools/gemini/tests -v
python3 -m py_compile tools/gemini/*.py
```
