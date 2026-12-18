# 测试样例

这些文件既是给使用者的配置模板，也是自动化回归用例：

- `cargo test` 中的 `tests/examples.rs` 会逐个读取并校验；
- `scripts/run_samples.sh` 会用编译好的程序跑一遍，检查导出文件与报错文案。

## 正常样例

| 文件 | 规模 | 预期结果 | 覆盖点 |
| --- | --- | --- | --- |
| `minimal.json` | 2 组 × 2 队，1 天 2 时段，1 场地 | 2 场，评分 0，裁判排满 | 同场地两场互裁 |
| `single-zone.json` | 2 组 × 4 队，3 天 2 时段，2 场地 | 12 场，评分 0，裁判排满 | 无跨区、容量刚好用满 |
| `annotated.txt` | 2 组 × 4 队，3 天 2 时段，2 场地 | 12 场，评分 0，裁判排满 | `.txt` 后缀、`//` 与 `/* */` 注释、尾逗号 |
| `cross-limited.json` | 2 组 × 6 队，6 天 2 时段，4 场地 | 30 场，评分 0，裁判排满 | 仅周六允许跨区（`weekendDays: [5]`） |
| `sample.json` | 4 组 × 7 队，9 天 2 时段，9 场地 | 84 场，评分 0，裁判排满 | 接近真实规模；全量费用流后人均 6–6 |
| `tight.json` | 4 组 × 9 队，9 天 2 时段，9 场地 | 144 场，评分 78，裁判排满 | 极限档位，触发轮转法兜底并给出提示；人均 8–8 |

`tight.json` 的分数不为 0 是**预期行为**：144 场要精确塞进 162 个位置、每队 8 场 / 9 天，
轮次不可拆分，必然有跨区比赛落在计分日。程序会在 stderr 明确提示这一点。

## 错误样例

`invalid/` 下每个文件都会触发一类中文报错，关键字记录在 `invalid/expect.txt`。
调整报错文案时，记得同步更新这张表，否则测试会失败。

| 文件 | 触发的问题 |
| --- | --- |
| `no-dates.json` | 没有比赛日期 |
| `duplicate-team.json` | 队伍重名 |
| `unknown-zone.json` | 队伍引用了不存在的赛区 |
| `reversed-session.json` | 时段结束早于开始 |
| `too-many-matches.json` | 每队场次超过比赛日数量 |
| `cross-overflow.json` | 跨区场次超过允许跨区的日子 |
| `zone-without-venue.json` | 赛区有队伍但没有场地 |
| `bad-json.json` | JSON 语法错误 |

## 跑一遍

```bash
cargo test                      # 含 examples 的正反用例

./scripts/build-linux.sh        # 先生成 release 产物
./scripts/run_samples.sh        # 逐个跑样例并检查导出与报错
```
