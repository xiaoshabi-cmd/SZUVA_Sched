mod common;

use sched::model::Placement;
use sched::schedule;

fn json() -> String {
    r#"
{
  "name": "重定位测试",
  "zones": [
    { "name": "东", "venues": ["东1场"] },
    { "name": "西", "venues": ["西1场"] }
  ],
  "groups": [
    { "name": "A组", "teams": [
      { "name": "东甲", "zone": "东" },
      { "name": "东乙", "zone": "东" },
      { "name": "西丙", "zone": "西" },
      { "name": "西丁", "zone": "西" }
    ]}
  ],
  "dates": [
    { "date": "2026-11-06", "sessions": [ { "name": "第一场", "start": "19:00", "end": "20:30" } ] },
    { "date": "2026-11-07", "sessions": [ { "name": "第一场", "start": "19:00", "end": "20:30" } ] },
    { "date": "2026-11-08", "sessions": [ { "name": "第一场", "start": "19:00", "end": "20:30" } ] },
    { "date": "2026-11-13", "sessions": [ { "name": "第一场", "start": "19:00", "end": "20:30" } ] },
    { "date": "2026-11-14", "sessions": [ { "name": "第一场", "start": "19:00", "end": "20:30" } ] },
    { "date": "2026-11-15", "sessions": [ { "name": "第一场", "start": "19:00", "end": "20:30" } ] }
  ],
  "options": { "seed": 0, "restarts": 1 }
}
"#
    .to_string()
}

#[test]
fn scored_cross_moves_to_free_weekend_slot() {
    let model = common::load(&json());
    let find = |a: &str, b: &str| {
        let left = model.teams.iter().find(|t| t.name == a).unwrap().id;
        let right = model.teams.iter().find(|t| t.name == b).unwrap().id;
        model
            .matches
            .iter()
            .find(|m| (m.a == left && m.b == right) || (m.a == right && m.b == left))
            .unwrap()
            .id
    };

    let ac = find("东甲", "西丙");
    let ab = find("东甲", "东乙");
    let cd = find("西丙", "西丁");
    let ad = find("东甲", "西丁");
    let bc = find("东乙", "西丙");
    let bd = find("东乙", "西丁");

    let mut assign = vec![None; model.matches.len()];
    let mut put = |match_id: usize, day: usize, venue: usize| {
        assign[match_id] = Some(Placement {
            day,
            session: 0,
            venue,
        });
    };
    put(ac, 0, 0); // 周五计分日，跨区：西丙是客队
    put(ab, 2, 0);
    put(cd, 2, 1);
    put(ad, 4, 0);
    put(bc, 4, 1);
    put(bd, 5, 0);

    let before = schedule::score::evaluate(&model, &assign);
    assert_eq!(before.total, 1, "初始只有周五那场跨区计分");

    let moved = schedule::relocate_cross(&model, &mut assign);
    assert_eq!(moved, 1, "应当恰好搬走一场");
    assert_eq!(assign[ac].unwrap().day, 1, "东甲 vs 西丙 应搬到周六空位");

    let after = schedule::score::evaluate(&model, &assign);
    assert_eq!(after.total, 0, "搬走后计分日不应再有跨区");
    common::assert_schedule_valid(&model, &assign);
}
