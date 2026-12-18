#!/usr/bin/env bash
# 终端启动包装：供 .desktop 启动器调用，让双击/拖拽在 KDE 等桌面里可用。
# 直接运行时等价于 target/release/sched。
set -uo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="$DIR/target/release/sched"

if [ ! -x "$BIN" ]; then
    echo "找不到可执行文件：$BIN" >&2
    echo "请先在项目目录运行 scripts/build-linux.sh" >&2
    exit 1
fi

"$BIN" "$@"
