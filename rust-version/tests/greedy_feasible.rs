mod common;

use sched::schedule;

#[test]
fn standard_config_fully_scheduled() {
    let model = common::load(&common::standard_json());
    let result = schedule::plan(&model).expect("应当排出完整赛程");
    common::assert_schedule_valid(&model, &result.assign);
    assert_eq!(
        result.assign.iter().filter(|item| item.is_some()).count(),
        model.matches.len()
    );
    assert_eq!(
        result.detail.total, 0,
        "这套配置的周五都能只排同赛区比赛，评分应为 0"
    );
}

#[test]
fn deterministic_with_same_seed() {
    let model = common::load(&common::standard_json());
    let first = schedule::plan(&model).expect("第一次排期失败");
    let second = schedule::plan(&model).expect("第二次排期失败");
    assert_eq!(
        first.assign, second.assign,
        "同样输入与种子必须得到同样赛程"
    );
    assert_eq!(first.detail.total, second.detail.total);
}

#[test]
fn three_team_groups_scheduled() {
    let model = common::load(&common::dynamic_json());
    let result = schedule::plan(&model).expect("3 队小组应当可排");
    common::assert_schedule_valid(&model, &result.assign);
    assert_eq!(model.matches.len(), 6);
    assert_eq!(model.days.len(), 3);
}

#[test]
fn cross_zone_matches_never_land_on_scored_day() {
    let model = common::load(&common::standard_json());
    let result = schedule::plan(&model).expect("排期失败");
    for m in &model.matches {
        if !m.cross {
            continue;
        }
        let placement = result.assign[m.id].expect("比赛未排入");
        assert!(
            !model.days[placement.day].scored,
            "跨赛区比赛 {} 被排到了计分日",
            model.match_label(m.id)
        );
    }
}
