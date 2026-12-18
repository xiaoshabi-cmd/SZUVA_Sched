mod common;

use sched::model::{Placement, SplitMix64};
use sched::referee;
use sched::schedule;

#[test]
fn fills_all_referees_on_standard_config() {
    let model = common::load(&common::standard_json());
    let result = schedule::plan(&model).expect("排期失败");
    let referees = referee::assign_all(&model, &result.assign);

    common::assert_referees_valid(&model, &result.assign, &referees);
    assert!(
        referees.unfilled.is_empty(),
        "标准配置应当排满，实际未安排：{}",
        referees.unfilled.len()
    );
    assert_eq!(referees.total_assignments, (model.matches.len() * 2) as u32);
}

#[test]
fn same_venue_same_day_pairs_swap_referees() {
    let json = r#"
    {
      "zones": [ { "name": "东", "venues": ["唯一场地"] } ],
      "groups": [
        { "name": "A组", "teams": [
          { "name": "甲", "zone": "东" }, { "name": "乙", "zone": "东" } ]},
        { "name": "B组", "teams": [
          { "name": "丙", "zone": "东" }, { "name": "丁", "zone": "东" } ]},
      ],
      "dates": [ { "date": "2026-03-06", "sessions": [
        { "name": "第一场", "start": "19:00", "end": "20:30" },
        { "name": "第二场", "start": "20:30", "end": "22:00" },
      ]}],
    }
    "#;
    let model = common::load(json);
    let result = schedule::plan(&model).expect("排期失败");
    let referees = referee::assign_all(&model, &result.assign);

    assert!(referees.unfilled.is_empty());
    for m in &model.matches {
        assert_eq!(referees.per_match[m.id].len(), 2);
        assert_eq!(referees.source[m.id], "互裁");
    }
    // 两场互换：每支队伍恰好执裁 1 场。
    for load in &referees.loads {
        assert_eq!(*load, 1);
    }
}

#[test]
fn flow_fills_gap_when_pairing_cannot() {
    let json = r#"
    {
      "zones": [ { "name": "东", "venues": ["东1场", "东2场"] } ],
      "groups": [
        { "name": "A组", "teams": [
          { "name": "甲", "zone": "东" }, { "name": "乙", "zone": "东" } ]},
        { "name": "B组", "teams": [
          { "name": "丙", "zone": "东" }, { "name": "丁", "zone": "东" } ]},
      ],
      "dates": [ { "date": "2026-03-06", "sessions": [
        { "name": "第一场", "start": "19:00", "end": "20:30" },
        { "name": "第二场", "start": "20:30", "end": "22:00" },
      ]}],
    }
    "#;
    let model = common::load(json);

    // 手工把两场比赛拆到两块场地、不同时段：当天没有"不参赛队伍"，互裁必然失败，
    // 但两队当天都在同一赛区比赛，费用流应当能补齐。
    let mut assign = vec![None; model.matches.len()];
    assign[0] = Some(Placement {
        day: 0,
        session: 0,
        venue: 0,
    });
    assign[1] = Some(Placement {
        day: 0,
        session: 1,
        venue: 1,
    });

    let referees = referee::assign_all(&model, &assign);
    common::assert_referees_valid(&model, &assign, &referees);
    assert!(
        referees.unfilled.is_empty(),
        "费用流应当补齐：{:?}",
        referees
            .unfilled
            .iter()
            .map(|item| item.reason.clone())
            .collect::<Vec<_>>()
    );
    assert!(
        referees.source.iter().all(|source| *source == "兜底"),
        "这两场应当由费用流补齐，实际来源：{:?}",
        referees.source
    );
}

#[test]
fn marks_pending_instead_of_failing() {
    let json = r#"
    {
      "zones": [ { "name": "东", "venues": ["唯一场地"] } ],
      "groups": [ { "name": "A组", "teams": [
        { "name": "甲", "zone": "东" }, { "name": "乙", "zone": "东" } ]} ],
      "dates": [ { "date": "2026-03-06", "sessions": [
        { "name": "第一场", "start": "19:00", "end": "20:30" } ]} ],
    }
    "#;
    let model = common::load(json);
    let mut rng = SplitMix64::new(0);
    let assign = schedule::greedy::run(&model, &mut rng).expect("单场比赛应当可排");

    let referees = referee::assign_all(&model, &assign);
    assert_eq!(referees.unfilled.len(), 1, "只有两支队伍，凑不出裁判");
    assert_eq!(referees.unfilled[0].missing, 2);
    assert_eq!(referees.source[0], "待定");
}

#[test]
fn same_college_teams_cannot_referee_each_other() {
    // 计一与计二同学院但分属两组：全局费用流也不能让任何一方执裁对方。
    let json = r#"
    {
      "zones": [ { "name": "东", "venues": ["唯一场地"] } ],
      "groups": [
        { "name": "A组", "teams": [
          { "name": "计一", "zone": "东", "college": "计算机" },
          { "name": "高电", "zone": "东" } ]},
        { "name": "B组", "teams": [
          { "name": "计二", "zone": "东", "college": "计算机" },
          { "name": "化管", "zone": "东" } ]},
        { "name": "C组", "teams": [
          { "name": "经济", "zone": "东" },
          { "name": "医学", "zone": "东" } ]},
      ],
      "dates": [ { "date": "2026-03-06", "sessions": [
        { "name": "第一场", "start": "18:30", "end": "19:50" },
        { "name": "第二场", "start": "20:00", "end": "21:20" },
        { "name": "第三场", "start": "21:30", "end": "22:50" },
      ]}],
    }
    "#;
    let model = common::load(json);
    let result = schedule::plan(&model).expect("排期失败");
    let referees = referee::assign_all(&model, &result.assign);

    common::assert_referees_valid(&model, &result.assign, &referees);
    let ji = model.teams.iter().find(|t| t.name == "计一").unwrap().id;
    let ji2 = model.teams.iter().find(|t| t.name == "计二").unwrap().id;
    for m in &model.matches {
        if m.a == ji || m.b == ji {
            assert!(
                !referees.per_match[m.id].contains(&ji2),
                "计二不能执裁计一的比赛"
            );
        }
        if m.a == ji2 || m.b == ji2 {
            assert!(
                !referees.per_match[m.id].contains(&ji),
                "计一不能执裁计二的比赛"
            );
        }
    }
    assert!(
        referees.unfilled.is_empty(),
        "费用流应当能补齐：{:?}",
        referees
            .unfilled
            .iter()
            .map(|item| item.reason.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
fn expedition_referee_fills_gap_across_zones() {
    // 东赛区当天只有一场比赛，赛区内的空闲队伍凑不齐 2 名裁判；
    // 西赛区两队当天打的是同赛区比赛（无异校区比赛），按软规则可远征补位。
    let json = r#"
    {
      "zones": [
        { "name": "东", "venues": ["东1场"] },
        { "name": "西", "venues": ["西1场"] }
      ],
      "groups": [
        { "name": "A组", "teams": [
          { "name": "东甲", "zone": "东" }, { "name": "东乙", "zone": "东" } ]},
        { "name": "B组", "teams": [
          { "name": "西丙", "zone": "西" }, { "name": "西丁", "zone": "西" } ]},
        { "name": "C组", "teams": [
          { "name": "西戊", "zone": "西" }, { "name": "西己", "zone": "西" } ]},
      ],
      "dates": [ { "date": "2026-03-06", "sessions": [
        { "name": "第一场", "start": "18:30", "end": "19:50" },
        { "name": "第二场", "start": "20:00", "end": "21:20" },
        { "name": "第三场", "start": "21:30", "end": "22:50" },
      ]}],
    }
    "#;
    let model = common::load(json);
    // 东赛区当天 1 场（东甲 vs 东乙，同赛区，两支队都在比赛 → 赛区内无人可裁）；
    // 西赛区 2 场互裁（西丙/西丁 与 西戊/西己，分别在第二、三时段）。
    // 西赛区队伍执裁东赛区（第一时段）= 远征。
    let mut assign = vec![None; model.matches.len()];
    let find = |a: &str, b: &str| {
        let (ta, tb) = (
            model.teams.iter().find(|t| t.name == a).unwrap().id,
            model.teams.iter().find(|t| t.name == b).unwrap().id,
        );
        model
            .matches
            .iter()
            .find(|m| (m.a == ta && m.b == tb) || (m.a == tb && m.b == ta))
            .unwrap()
            .id
    };
    let east = find("东甲", "东乙");
    let west1 = find("西丙", "西丁");
    let west2 = find("西戊", "西己");
    assign[east] = Some(Placement {
        day: 0,
        session: 0,
        venue: 0,
    });
    assign[west1] = Some(Placement {
        day: 0,
        session: 1,
        venue: 1,
    });
    assign[west2] = Some(Placement {
        day: 0,
        session: 2,
        venue: 1,
    });

    let referees = referee::assign_all(&model, &assign);
    common::assert_referees_valid(&model, &assign, &referees);
    assert!(
        referees.unfilled.is_empty(),
        "远征执裁应当补齐：{:?}",
        referees
            .unfilled
            .iter()
            .map(|item| item.reason.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(referees.source[east], "远征", "东赛区应安排远征裁判");

    // 远征只能出现在东赛区那一场，且恰好 2 人次：西赛区两场可以互相执裁，
    // 不需要把西区队伍再跨到东区以外的地方。
    let mut cross_zone = 0usize;
    for m in &model.matches {
        let placement = assign[m.id].unwrap();
        let venue_zone = model.venues[placement.venue].zone;
        for team in &referees.per_match[m.id] {
            if model.teams[*team].zone != venue_zone {
                cross_zone += 1;
            }
        }
    }
    assert_eq!(cross_zone, 2, "远征应当恰好 2 人次，而不是更多");
}

#[test]
fn multi_college_list_blocks_refereeing() {
    // 联队同时属于两个学院：与其中任何一个学院的队伍都互不执裁。
    // 联队 college = ["计算机", "数学"]，环状互裁中与 计一(计算机) 的场次
    // 相邻时会被撤下，由费用流从 C 组补位。
    let json = r#"
    {
      "zones": [ { "name": "东", "venues": ["唯一场地"] } ],
      "groups": [
        { "name": "A组", "teams": [
          { "name": "计一", "zone": "东", "college": "计算机" },
          { "name": "乙", "zone": "东" } ]},
        { "name": "B组", "teams": [
          { "name": "联队", "zone": "东", "college": ["计算机", "数学"] },
          { "name": "丙", "zone": "东" } ]},
        { "name": "C组", "teams": [
          { "name": "丁", "zone": "东" },
          { "name": "戊", "zone": "东" } ]},
      ],
      "dates": [ { "date": "2026-03-06", "sessions": [
        { "name": "第一场", "start": "18:30", "end": "19:50" },
        { "name": "第二场", "start": "20:00", "end": "21:20" },
        { "name": "第三场", "start": "21:30", "end": "22:50" },
      ]}],
    }
    "#;
    let model = common::load(json);
    let liandui = model.teams.iter().find(|t| t.name == "联队").unwrap();
    assert_eq!(
        liandui.college,
        vec!["计算机".to_string(), "数学".to_string()],
        "联队的学院列表应被完整解析"
    );
    let result = schedule::plan(&model).expect("排期失败");
    let referees = referee::assign_all(&model, &result.assign);

    common::assert_referees_valid(&model, &result.assign, &referees);
    assert!(
        referees.unfilled.is_empty(),
        "费用流应当能补齐：{:?}",
        referees
            .unfilled
            .iter()
            .map(|item| item.reason.clone())
            .collect::<Vec<_>>()
    );
    // 联队（计算机 + 数学）与计一（计算机）互相不能执裁。
    let ji = model.teams.iter().find(|t| t.name == "计一").unwrap().id;
    let lian = model.teams.iter().find(|t| t.name == "联队").unwrap().id;
    for m in &model.matches {
        if m.a == ji || m.b == ji {
            assert!(
                !referees.per_match[m.id].contains(&lian),
                "联队不能执裁计一的比赛"
            );
        }
        if m.a == lian || m.b == lian {
            assert!(
                !referees.per_match[m.id].contains(&ji),
                "计一不能执裁联队的比赛"
            );
        }
    }
}

#[test]
fn full_flow_minimizes_load_range() {
    // 旧版“互裁 + 缺口贪心”在 sample 上会给出 3–8；全量费用流应当压到 6–6。
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/sample.json");
    let model = sched::input::load(&path).expect("读取 examples/sample.json 失败");
    let result = schedule::plan(&model).expect("排期失败");
    let referees = referee::assign_all(&model, &result.assign);

    common::assert_referees_valid(&model, &result.assign, &referees);
    assert!(referees.unfilled.is_empty());
    assert!(
        referees.max_load() - referees.min_load() <= 1,
        "全量费用流应把极差压到 1 以内，实际 {}–{}",
        referees.min_load(),
        referees.max_load()
    );
}
