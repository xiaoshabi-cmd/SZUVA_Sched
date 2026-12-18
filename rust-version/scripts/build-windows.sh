#!/usr/bin/env bash
# 在 Arch Linux 上交叉编译 Windows 版本
set -euo pipefail

cd "$(dirname "$0")/.."

target="x86_64-pc-windows-gnu"

if ! command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
    cat >&2 <<'EOF'
缺少 mingw-w64 工具链，请先安装：
    sudo pacman -S mingw-w64-gcc
EOF
    exit 1
fi

if command -v rustup >/dev/null 2>&1; then
    if ! rustup target list --installed | grep -qx "$target"; then
        echo "安装 Windows 目标：$target"
        rustup target add "$target"
    fi
else
    if [ ! -d "$(rustc --print sysroot)/lib/rustlib/$target" ]; then
        cat >&2 <<'EOF'
当前 rustc 不是 rustup 管理的，缺少 Windows 标准库。
请安装 rustup 后执行：
    rustup target add x86_64-pc-windows-gnu
EOF
        exit 1
    fi
fi

cargo build --release --target "$target"

binary="target/$target/release/sched.exe"
size=$(stat -c%s "$binary")
echo "产物：$binary"
echo "体积：$((size / 1024)) KiB"
if [ "$size" -gt $((8 * 1024 * 1024)) ]; then
    echo "警告：超过 8 MB 目标，请检查依赖或 profile 配置" >&2
    exit 1
fi
