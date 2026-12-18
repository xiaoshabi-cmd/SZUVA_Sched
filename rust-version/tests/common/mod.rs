//! 测试共用：构造配置、校验排期与裁判结果。
#![allow(dead_code)]

use std::collections::HashSet;

use sched::input;
use sched::model::{Model, Placement};
use sched::referee::RefereeResult;

/// 2 个小组 × 4 队、2 个赛区、4 个比赛日（两个周五 + 两个周六），每天 2 个时段。
pub fn standard_json() -> String {
    r#"
{
  // 注释与尾逗号都应当被容忍
  "name": "测试联赛",
  "zones": [
    { "name": "东", "venues": ["东1场", "东2场"] },
    { "name": "西", "venues": ["西1场", "西2场"] },
  ],
  "groups": [
    { "name": "A组", "teams": [
      { "name": "东甲", "zone": "东" },
      { "name": "东乙", "zone": "东" },
      { "name": "西丙", "zone": "西" },
      { "name": "西丁", "zone": "西" },
    ]},
    { "name": "B组", "teams": [
      { "name": "东戊", "zone": "东" },
      { "name": "东己", "zone": "东" },
      { "name": "西庚", "zone": "西" },
      { "name": "西辛", "zone": "西" },
    ]},
  ],
  "dates": [
    { "date": "2026-03-06", "sessions": [
      { "name": "第一场", "start": "19:00", "end": "20:30" },
      { "name": "第二场", "start": "20:30", "end": "22:00" },
    ]},
    { "date": "2026-03-07", "sessions": [
      { "name": "第一场", "start": "19:00", "end": "20:30" },
      { "name": "第二场", "start": "20:30", "end": "22:00" },
    ]},
    { "date": "2026-03-13", "sessions": [
      { "name": "第一场", "start": "19:00", "end": "20:30" },
      { "name": "第二场", "start": "20:30", "end": "22:00" },
    ]},
    { "date": "2026-03-14", "sessions": [
      { "name": "第一场", "start": "19:00", "end": "20:30" },
      { "name": "第二场", "start": "20:30", "end": "22:00" },
    ]},
  ],
  "options": { "seed": 0, "restarts": 20 },
}
"#
    .to_string()
}

pub fn dynamic_json() -> String {
    r#"
{
  "name": "2 组 3 队",
  "zones": [ { "name": "东", "venues": ["东1场", "东2场"] } ],
  "groups": [
    { "name": "A组", "teams": [
      { "name": "甲", "zone": "东" },
      { "name": "乙", "zone": "东" },
      { "name": "丙", "zone": "东" },
    ]},
    { "name": "B组", "teams": [
      { "name": "丁", "zone": "东" },
      { "name": "戊", "zone": "东" },
      { "name": "己", "zone": "东" },
    ]},
  ],
  "dates": [
    { "date": "2026-03-06", "sessions": [
      { "name": "第一场", "start": "19:00", "end": "20:30" },
      { "name": "第二场", "start": "20:30", "end": "22:00" },
    ]},
    { "date": "2026-03-07", "sessions": [
      { "name": "第一场", "start": "19:00", "end": "20:30" },
      { "name": "第二场", "start": "20:30", "end": "22:00" },
    ]},
    { "date": "2026-03-08", "sessions": [
      { "name": "第一场", "start": "19:00", "end": "20:30" },
      { "name": "第二场", "start": "20:30", "end": "22:00" },
    ]},
  ],
  "options": { "seed": 7, "restarts": 10 },
}
"#
    .to_string()
}

pub fn load(json: &str) -> Model {
    input::parse_str(json).unwrap_or_else(|err| panic!("解析失败：{} | {}", err.message, err.hint))
}

pub fn assert_schedule_valid(model: &Model, assign: &[Option<Placement>]) {
    let mut team_day = vec![vec![0usize; model.days.len()]; model.teams.len()];
    let mut slot: HashSet<(usize, usize, usize)> = HashSet::new();

    for m in &model.matches {
        let placement = assign[m.id].unwrap_or_else(|| panic!("比赛 {} 没有排入", m.id));
        let day = &model.days[placement.day];
        let venue = &model.venues[placement.venue];

        assert!(
            slot.insert((placement.day, placement.session, placement.venue)),
            "同一场地同一时段安排了多场比赛"
        );
        assert!(
            venue.supports(m.group),
            "场地 {} 不支持小组 {}",
            venue.name,
            model.group_name(m.group)
        );
        assert!(
            m.allowed_zones.contains(&venue.zone),
            "比赛 {} 被排到了无权使用的赛区",
            m.id
        );
        if m.cross {
            assert!(day.allow_cross, "跨赛区比赛被排到了不允许跨区的日期");
        }
        team_day[m.a][placement.day] += 1;
        team_day[m.b][placement.day] += 1;
    }

    for (team, per_day) in team_day.iter().enumerate() {
        for count in per_day {
            assert!(
                *count <= 1,
                "{} 同一天被安排了多场比赛",
                model.team_name(team)
            );
        }
    }
}

pub fn assert_referees_valid(
    model: &Model,
    assign: &[Option<Placement>],
    referees: &RefereeResult,
) {
    let mut occupied: HashSet<(usize, usize, usize)> = HashSet::new();
    for m in &model.matches {
        let placement = assign[m.id].unwrap();
        let list = &referees.per_match[m.id];
        assert!(list.len() <= 2, "一场比赛最多两名裁判");
        let unique: HashSet<usize> = list.iter().copied().collect();
        assert_eq!(unique.len(), list.len(), "同一场比赛出现重复裁判");
        for referee in list {
            assert!(*referee != m.a && *referee != m.b, "裁判执裁了本队比赛");
            let own_college = &model.teams[*referee].college;
            assert!(
                !(same_college(own_college, &model.teams[m.a].college)
                    || same_college(own_college, &model.teams[m.b].college)),
                "{} 与对阵双方同学院，不应执裁",
                model.team_name(*referee)
            );
            assert!(
                occupied.insert((*referee, placement.day, placement.session)),
                "同一裁判在同一时段被安排了两场"
            );
            let own = &model.teams[*referee];
            let venue_zone = model.venues[placement.venue].zone;
            let plays_today = model.matches.iter().find_map(|other| {
                if other.a != own.id && other.b != own.id {
                    return None;
                }
                let played = assign[other.id]?;
                (played.day == placement.day)
                    .then(|| (model.venues[played.venue].zone, other.cross))
            });
            // 远征执裁（软规则）：允许到其他赛区，但本队当日不得有异校区比赛。
            // 当日无本队比赛时天然满足，不需要额外检查。
            if let Some((zone, is_cross)) = plays_today {
                assert!(
                    zone == venue_zone || !is_cross,
                    "{} 当日有异校区比赛，不应远征执裁",
                    model.team_name(*referee)
                );
            }
        }
    }
}

/// 双方都填写了 college 且存在相同学院时视为同学院。
fn same_college(left: &[String], right: &[String]) -> bool {
    !left.is_empty() && !right.is_empty() && left.iter().any(|one| right.contains(one))
}
