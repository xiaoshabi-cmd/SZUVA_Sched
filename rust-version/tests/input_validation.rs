mod common;

use sched::input;

fn error_of(json: &str) -> (String, String) {
    match input::parse_str(json) {
        Ok(_) => panic!("这份配置本应报错"),
        Err(err) => (err.message, err.hint),
    }
}

#[test]
fn tolerates_comments_and_trailing_commas() {
    let json = r#"
    {
      // 单行注释
      "name": "宽容解析",
      /* 块注释 */
      "zones": [ { "name": "东", "venues": ["1号场"], }, ],
      "groups": [ { "name": "A组", "teams": [
        { "name": "甲", "zone": "东" },
        { "name": "乙", "zone": "东" },
      ]}],
      "dates": [ { "date": "2026-03-06", "sessions": [ { "start": "19:00", "end": "20:30" } ] } ],
    }
    "#;
    let model = input::parse_str(json).expect("应当解析成功");
    assert_eq!(model.name, "宽容解析");
    assert_eq!(model.matches.len(), 1);
    assert_eq!(model.days.len(), 1);
}

#[test]
fn rejects_duplicate_team_names() {
    let json = r#"
    {
      "zones": [ { "name": "东", "venues": ["1号场"] } ],
      "groups": [
        { "name": "A组", "teams": [
          { "name": "甲", "zone": "东" }, { "name": "乙", "zone": "东" } ]},
        { "name": "B组", "teams": [
          { "name": "甲", "zone": "东" }, { "name": "丙", "zone": "东" } ]},
      ],
      "dates": [ { "date": "2026-03-06", "sessions": [ { "start": "19:00", "end": "20:30" } ] } ],
    }
    "#;
    let (message, hint) = error_of(json);
    assert!(message.contains("队伍名称重复"), "实际：{}", message);
    assert!(!hint.is_empty());
}

#[test]
fn rejects_unknown_zone() {
    let json = r#"
    {
      "zones": [ { "name": "东", "venues": ["1号场"] } ],
      "groups": [ { "name": "A组", "teams": [
        { "name": "甲", "zone": "南" }, { "name": "乙", "zone": "东" } ]} ],
      "dates": [ { "date": "2026-03-06", "sessions": [ { "start": "19:00", "end": "20:30" } ] } ],
    }
    "#;
    let (message, _) = error_of(json);
    assert!(message.contains("赛区「南」不存在"), "实际：{}", message);
}

#[test]
fn rejects_reversed_sessions() {
    let json = r#"
    {
      "zones": [ { "name": "东", "venues": ["1号场"] } ],
      "groups": [ { "name": "A组", "teams": [
        { "name": "甲", "zone": "东" }, { "name": "乙", "zone": "东" } ]} ],
      "dates": [ { "date": "2026-03-06", "sessions": [ { "start": "20:30", "end": "19:00" } ] } ],
    }
    "#;
    let (message, hint) = error_of(json);
    assert!(
        message.contains("结束时间不晚于开始时间"),
        "实际：{}",
        message
    );
    assert!(hint.contains("19:00"));
}

#[test]
fn rejects_too_many_matches_per_team() {
    // 5 支队伍单循环每队 4 场，但只有 3 个比赛日。
    let json = r#"
    {
      "zones": [ { "name": "东", "venues": ["1号场", "2号场"] } ],
      "groups": [ { "name": "A组", "teams": [
        { "name": "甲", "zone": "东" }, { "name": "乙", "zone": "东" },
        { "name": "丙", "zone": "东" }, { "name": "丁", "zone": "东" },
        { "name": "戊", "zone": "东" } ]} ],
      "dates": [
        { "date": "2026-03-06", "sessions": [ { "start": "19:00", "end": "20:30" } ] },
        { "date": "2026-03-07", "sessions": [ { "start": "19:00", "end": "20:30" } ] },
        { "date": "2026-03-08", "sessions": [ { "start": "19:00", "end": "20:30" } ] },
      ],
    }
    "#;
    let (message, hint) = error_of(json);
    assert!(message.contains("每队每天最多一场"), "实际：{}", message);
    assert!(hint.contains("增加比赛日期"));
}

#[test]
fn warns_cross_zone_overflow() {
    // 每队 2 场跨赛区比赛，但只有 1 个允许跨赛区的比赛日。
    // 计分日排跨区是软规则：配置可用，但校验阶段应给出警告。
    let json = r#"
    {
      "zones": [
        { "name": "东", "venues": ["东1场"] },
        { "name": "西", "venues": ["西1场"] }
      ],
      "groups": [ { "name": "A组", "teams": [
        { "name": "东甲", "zone": "东" }, { "name": "东乙", "zone": "东" },
        { "name": "西丙", "zone": "西" }, { "name": "西丁", "zone": "西" } ]} ],
      "dates": [
        { "date": "2026-03-06", "sessions": [ { "start": "19:00", "end": "20:30" } ] },
        { "date": "2026-03-07", "sessions": [ { "start": "19:00", "end": "20:30" } ] },
        { "date": "2026-03-08", "sessions": [ { "start": "19:00", "end": "20:30" } ] },
        { "date": "2026-03-09", "sessions": [ { "start": "19:00", "end": "20:30" } ] },
      ],
      "options": { "weekendDays": [5] },
    }
    "#;
    let model = input::parse_str(json).expect("该配置应当可用（软规则放行）");
    assert!(
        model
            .warnings
            .iter()
            .any(|warning| warning.contains("跨赛区比赛") && warning.contains("计分日")),
        "应警告跨区比赛将落在计分日，实际：{:?}",
        model.warnings
    );
}

#[test]
fn rejects_zone_without_venue() {
    let json = r#"
    {
      "zones": [
        { "name": "东", "venues": ["东1场"] },
        { "name": "西", "venues": [] }
      ],
      "groups": [ { "name": "A组", "teams": [
        { "name": "东甲", "zone": "东" }, { "name": "西乙", "zone": "西" } ]} ],
      "dates": [ { "date": "2026-03-06", "sessions": [ { "start": "19:00", "end": "20:30" } ] } ],
    }
    "#;
    let (message, _) = error_of(json);
    assert!(message.contains("却没有可用的场地"), "实际：{}", message);
}
