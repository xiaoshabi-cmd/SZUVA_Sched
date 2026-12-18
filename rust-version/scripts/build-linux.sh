#!/usr/bin/env bash
# Arch Linux 本地构建：检查 → 测试 → release → 体积校验
set -euo pipefail

cd "$(dirname "$0")/.."

if command -v cargo-fmt >/dev/null 2>&1 || cargo fmt --version >/dev/null 2>&1; then
    cargo fmt --check
else
    echo "提示：未安装 rustfmt，跳过格式检查"
fi

if cargo clippy --version >/dev/null 2>&1; then
    cargo clippy --all-targets -- -D warnings
else
    echo "提示：未安装 clippy，跳过静态检查"
fi

cargo test
cargo build --release

binary="target/release/sched"
size=$(stat -c%s "$binary")
echo "产物：$binary"
echo "体积：$((size / 1024)) KiB"
if [ "$size" -gt $((8 * 1024 * 1024)) ]; then
    echo "警告：超过 8 MB 目标，请检查依赖或 profile 配置" >&2
    exit 1
fi
