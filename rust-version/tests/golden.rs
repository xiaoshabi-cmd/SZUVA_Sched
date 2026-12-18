mod common;

use std::path::Path;

use sched::referee;
use sched::schedule;

fn render() -> String {
    let model = common::load(&common::standard_json());
    let result = schedule::plan(&model).expect("排期失败");
    let referees = referee::assign_all(&model, &result.assign);

    let mut lines = vec![format!(
        "score={} cross={} lower={} restarts={}",
        result.detail.total, result.detail.cross_total, result.lower_bound, result.restarts_run
    )];

    let mut ids: Vec<usize> = model.matches.iter().map(|m| m.id).collect();
    ids.sort_by_key(|id| {
        let placement = result.assign[*id].unwrap();
        (placement.day, placement.session, placement.venue)
    });

    for id in ids {
        let placement = result.assign[id].unwrap();
        let day = &model.days[placement.day];
        let session = &day.sessions[placement.session];
        let m = &model.matches[id];
        let names: Vec<&str> = referees.per_match[id]
            .iter()
            .map(|team| model.team_name(*team))
            .collect();
        lines.push(format!(
            "{} {} {} | {} vs {} | {}",
            day.date,
            session.name,
            model.venue_name(placement.venue),
            model.team_name(m.a),
            model.team_name(m.b),
            names.join("、")
        ));
    }
    lines.join("\n") + "\n"
}

#[test]
fn golden_snapshot() {
    let text = render();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/expected.txt");
    if std::env::var("GOLDEN_UPDATE").is_ok() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&path, &text).expect("写入黄金基线失败");
    }
    let expected = std::fs::read_to_string(&path)
        .expect("缺少黄金基线：先运行 GOLDEN_UPDATE=1 cargo test golden_snapshot 生成");
    assert_eq!(text, expected, "赛程与基线不一致");
}
