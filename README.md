# 赛事编排工具

同一套赛事编排能力的两个版本，按需要取用。

```
python-version/   旧版：浏览器界面 + 本地 HTTP 服务
rust-version/     新版：命令行 + 单文件二进制
```

## python-version（旧版）

完整的赛事编排器：抽签分组、日期与场地排期、50 套方案评分、义务裁判、5 张工作表的 Excel 导出。

- 入口：双击 `启动赛事编排器.bat`（或 `start.bat`），浏览器自动打开 `http://127.0.0.1:8765/`
- 运行环境：Python 3.10+，无第三方依赖
- 详细说明：`python-version/README.md`

## rust-version（新版）

从旧版裁剪出的极简工具：**不做抽签**，输入已经确定的分组，输出可直接打印的 Excel 赛程表，并顺带安排义务裁判。

- 入口：`sched 赛程.json`，或把配置文件拖到程序图标上；`sched --init` 生成带注释的示例
- 分发：单文件可执行（Linux 约 1.2 MB / Windows 约 1.1 MB），无需 Python
- 构建：`rust-version/scripts/build-linux.sh`、`rust-version/scripts/build-windows.sh`
- 详细说明：`rust-version/README.md`

## 两者的关系

新版只迁移了旧版 `engine.py` 的排期与裁判逻辑，接口完全重做；抽签、性别维度、网页界面不在新版的范围内。
如果两项能力都需要，请用旧版；只需要"已定分组 → 赛程表"，用新版更轻。
