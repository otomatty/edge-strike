#!/usr/bin/env bash
# 新地区のメニュー用背景。作業ディレクトリに依存せず、既存のユーザー設定を使わない。
set -eu
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rmdir "$work"' EXIT
for area in market grove plant; do
    cargo run --locked -p edge-client --example district_preview -- \
        --assets "$PWD/assets" --arena "$area" --preset high --width 1280 --height 720 \
        --config "$work/config.ron" --fov 57 --vsync false --fps-limit 0
done
