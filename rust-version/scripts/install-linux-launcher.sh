#!/usr/bin/env bash
# 在 Arch/KDE 上安装"双击可用、可拖拽"的启动器。
#
#   ./scripts/install-linux-launcher.sh
#
# 安装后：
#   - 应用菜单里出现「赛程编排」，双击打开终端；
#   - 把配置 JSON 拖到这个应用图标上，会直接在终端里生成赛程；
#   - ~/.local/bin/sched 软链到构建产物，终端里可直接敲 sched。
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT="$(pwd)"
BIN="$ROOT/target/release/sched"
WRAPPER="$ROOT/scripts/sched-terminal.sh"

if [ ! -x "$BIN" ]; then
    echo "找不到 $BIN，请先运行 scripts/build-linux.sh" >&2
    exit 1
fi
chmod +x "$WRAPPER"

# 找可用的终端：优先 konsole（KDE），其次 xterm。
TERMINAL=""
for candidate in konsole xterm; do
    if command -v "$candidate" >/dev/null 2>&1; then
        TERMINAL="$candidate"
        break
    fi
done
if [ -z "$TERMINAL" ]; then
    echo "没有找到 konsole 或 xterm，请先安装终端模拟器" >&2
    exit 1
fi

if [ "$TERMINAL" = "konsole" ]; then
    EXEC="konsole --hold -e \"$WRAPPER\" %f"
else
    EXEC="xterm -hold -e \"$WRAPPER\" %f"
fi

# 允许只生成到指定目录（便于测试或打包），默认装到用户目录。
APPS="${SCHED_DESKTOP_DIR:-$HOME/.local/share/applications}"
BIN_DIR="${SCHED_BIN_DIR:-$HOME/.local/bin}"
mkdir -p "$APPS"

cat > "$APPS/sched.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=赛程编排
Name[zh_CN]=赛程编排
Comment=把已确定的分组排成 Excel 赛程表
Exec=$EXEC
Icon=applications-office
Terminal=false
Categories=Office;
MimeType=application/json;text/plain;
StartupNotify=false
EOF

chmod +x "$APPS/sched.desktop"
update-desktop-database "$APPS" >/dev/null 2>&1 || true
if [ "$BIN_DIR" != "-" ]; then
    mkdir -p "$BIN_DIR"
    ln -sfn "$BIN" "$BIN_DIR/sched"
fi

echo "已安装："
echo "  启动器  $APPS/sched.desktop"
echo "  命令    $HOME/.local/bin/sched -> $BIN"
echo
echo "用法："
echo "  1. 应用菜单搜索「赛程编排」双击打开；"
echo "  2. 把配置 JSON 拖到该图标上，直接生成赛程；"
echo "  3. 终端直接运行：sched 配置.json -o 结果.xlsx"
