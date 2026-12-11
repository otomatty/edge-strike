# ブラウザ版の検証ビルド

`main` ではなく、入口の Worker (`client/web/worker.js`) が読む配信用のファイルだけを置くブランチです。

- 元のソース: ブランチ `claude/web-verify-build` の a38951b
- 作り方: `client/web/build.sh`、`edge_client_bg.wasm` は `gzip -9` で圧縮
