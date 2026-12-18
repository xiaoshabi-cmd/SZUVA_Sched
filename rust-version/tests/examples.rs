//! 把 `examples/` 下的样例当作回归用例：
//! 正常样例必须排出完整赛程且满足硬约束，错误样例必须给出约定的中文报错。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use sched::input;
use sched::model::{Model, Placement};
use sched::schedule;

fn examples_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples")
}

fn valid_examples() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(examples_dir())
        .expect("examples 目录不存在")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            matches!(
                path.extension().and_then(|value| value.to_str()),
                Some("json") | Some("txt")
            )
        })
        .collect();
    files.sort();
    files
}

fn check_schedule(
    model: &Model,
    assign: &[Option<Placement>],
    allow_scored_cross: bool,
    name: &str,
) {
    let mut slots: HashSet<(usize, usize, usize)> = HashSet::new();
    let mut team_day = vec![vec![0usize; model.days.len()]; model.teams.len()];

    for m in &model.matches {
        let placement = assign[m.id]
            .unwrap_or_else(|| panic!("{name}：{} 没有被排入", model.match_label(m.id)));
        assert!(
            slots.insert((placement.day, placement.session, placement.venue)),
            "{name}：同一场地同一时段被安排了多场比赛"
        );
        let venue = &model.venues[placement.venue];
        assert!(venue.supports(m.group), "{name}：场地不支持该小组");
        assert!(
            m.allowed_zones.contains(&venue.zone),
            "{name}：比赛被排到无权使用的赛区"
        );
        if m.cross && !allow_scored_cross {
            assert!(
                model.days[placement.day].allow_cross,
                "{name}：跨赛区比赛被排到了不允许跨区的日期"
            );
        }
        team_day[m.a][placement.day] += 1;
        team_day[m.b][placement.day] += 1;
    }

    for (team, per_day) in team_day.iter().enumerate() {
        for count in per_day {
            assert!(
                *count <= 1,
                "{name}：{} 同一天被安排了多场比赛",
                model.team_name(team)
            );
        }
    }
}

#[test]
fn valid_examples_schedule_completely() {
    let files = valid_examples();
    assert!(!files.is_empty(), "examples 目录下没有样例");

    for path in files {
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("?")
            .to_string();
        let model = input::load(&path)
            .unwrap_or_else(|err| panic!("{name} 解析失败：{}（建议：{}）", err.message, err.hint));
        let result = schedule::plan(&model)
            .unwrap_or_else(|err| panic!("{name} 排期失败：{}（建议：{}）", err.message, err.hint));

        // 极限样例（轮转法兜底）与触发软规则的样例（跨区溢出警告）都
        // 允许计分日出现跨区比赛。
        let allow_scored_cross = name == "tight.json" || !model.warnings.is_empty();
        check_schedule(&model, &result.assign, allow_scored_cross, &name);

        if name == "tight.json" {
            assert!(!result.warnings.is_empty(), "{name}：走兜底时应当给出提示");
        }
    }
}

#[test]
fn invalid_examples_report_expected_message() {
    let manifest_path = examples_dir().join("invalid/expect.txt");
    let manifest = std::fs::read_to_string(&manifest_path).expect("缺少 invalid/expect.txt");

    let mut checked = 0;
    for line in manifest.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (name, keyword) = line
            .split_once('|')
            .unwrap_or_else(|| panic!("expect.txt 行格式应为「文件名|关键字」：{line}"));
        let path = examples_dir().join("invalid").join(name);
        let error = match input::load(&path) {
            Ok(_) => panic!("{name} 本应解析失败"),
            Err(err) => err,
        };
        assert!(
            error.message.contains(keyword),
            "{name} 的报错「{}」里没有「{}」",
            error.message,
            keyword
        );
        assert!(!error.hint.is_empty(), "{name} 的报错缺少修复建议");
        checked += 1;
    }
    assert!(checked >= 5, "错误样例太少：{checked}");
}
