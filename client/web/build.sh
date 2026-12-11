#!/usr/bin/env bash
# ブラウザ版をビルドし、client/web/pkg/ に edge_client.js と edge_client_bg.wasm を出力する。
# 前提: rustup target add wasm32-unknown-unknown と、Cargo.lock と同じ版の wasm-bindgen-cli。
set -euo pipefail
cd "$(dirname "$0")/../.."
RUSTFLAGS='--cfg getrandom_backend="wasm_js"' \
  cargo build -p edge-client --release --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-name edge_client --out-dir client/web/pkg \
  target/wasm32-unknown-unknown/release/edge-client.wasm
if command -v wasm-opt > /dev/null; then
  wasm-opt -Os --strip-debug --strip-producers --enable-bulk-memory --enable-nontrapping-float-to-int \
    client/web/pkg/edge_client_bg.wasm -o client/web/pkg/edge_client_bg.wasm
fi
ls -l client/web/pkg
