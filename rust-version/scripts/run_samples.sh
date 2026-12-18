#!/usr/bin/env bash
# 跑一遍全部测试样例：
#   1. examples/*.json 与 examples/*.txt 必须成功，且导出的 xlsx 有三张工作表；
#   2. examples/invalid/*.json 必须按 expect.txt 里的关键字报错，退出码为 2。
set -uo pipefail

cd "$(dirname "$0")/.."

BIN="${BIN:-./target/release/sched}"
if [ ! -x "$BIN" ]; then
    echo "未找到 $BIN，请先运行 scripts/build-linux.sh" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

pass=0
fail=0

sheet_count() {
    if command -v unzip >/dev/null 2>&1; then
        unzip -l "$1" 2>/dev/null | grep -c 'xl/worksheets/sheet'
    else
        python3 - "$1" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as archive:
    print(sum(1 for name in archive.namelist() if name.startswith("xl/worksheets/sheet")))
PY
    fi
}

echo "== 正常样例 =="
for file in examples/*.json examples/*.txt; do
    [ -e "$file" ] || continue
    name=$(basename "$file")
    stem=${name%.*}
    out="$work/$stem.xlsx"

    "$BIN" "$file" -o "$out" >"$work/$stem.out" 2>"$work/$stem.err"
    code=$?
    if [ "$code" -ne 0 ]; then
        echo "FAIL  $name：本应成功，实际退出码 $code"
        sed 's/^/      /' "$work/$stem.err"
        fail=$((fail + 1))
        continue
    fi

    if [ ! -s "$out" ]; then
        echo "FAIL  $name：没有生成 xlsx"
        fail=$((fail + 1))
        continue
    fi

    sheets=$(sheet_count "$out")
    if [ "$sheets" -ne 3 ]; then
        echo "FAIL  $name：工作表数量为 $sheets，期望 3"
        fail=$((fail + 1))
        continue
    fi

    summary=$(grep -o '比赛：[0-9]* 场' "$work/$stem.out" | head -1)
    score=$(grep -o '评分：[0-9]* 分' "$work/$stem.out" | head -1)
    # 裁判警告走 stderr，两个流都要看。
    pending=$(cat "$work/$stem.out" "$work/$stem.err" | grep -o '注意：[0-9]* 场比赛的裁判未排满' | head -1)
    printf 'PASS  %-22s %s  %s  %s\n' "$name" "$summary" "$score" "${pending:-裁判已排满}"
    pass=$((pass + 1))
done

echo
echo "== 错误样例 =="
while IFS='|' read -r name keyword; do
    case "$name" in
        ''|'#'*) continue ;;
    esac
    file="examples/invalid/$name"
    if [ ! -e "$file" ]; then
        echo "FAIL  $name：文件不存在"
        fail=$((fail + 1))
        continue
    fi

    "$BIN" "$file" -q -o "$work/${name%.*}.xlsx" >"$work/$name.out" 2>"$work/$name.err"
    code=$?
    if [ "$code" -ne 2 ]; then
        echo "FAIL  $name：退出码 $code，期望 2"
        sed 's/^/      /' "$work/$name.err"
        fail=$((fail + 1))
        continue
    fi

    if ! grep -q "$keyword" "$work/$name.err"; then
        echo "FAIL  $name：报错里没有出现「$keyword」"
        sed 's/^/      /' "$work/$name.err"
        fail=$((fail + 1))
        continue
    fi

    message=$(grep '^错误：' "$work/$name.err" | head -1)
    printf 'PASS  %-22s %s\n' "$name" "$message"
    pass=$((pass + 1))
done < examples/invalid/expect.txt

echo
echo "通过 $pass 项，失败 $fail 项"
[ "$fail" -eq 0 ]
