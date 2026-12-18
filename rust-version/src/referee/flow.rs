//! 全量最小费用流裁判编排：所有比赛一起建图、全局求解。
//!
//! 目标按**字典序**排列，靠费用数量级保证：
//!
//! 1. **远征人次最少**。远征费按题目规模推导，必须严格大于“其余全部成本之和”，
//!    否则求解器会用一次远征去换若干场次的均摊——旧版固定 100 分的远征费在
//!    全局流里远远不够（光均摊成本的量级就是 `场次^2`）。
//! 2. **执裁场次最均衡**。先二分出可行的最小“每队最大场次”，再用凸成本
//!    （第 k 场的边际成本 `2k-1`，累计 `L^2`）把方差压到最小，从而把极差压到最小。
//! 3. **尽量留在本场地**。同场地 0，其余（本区空闲队 / 同区换场）都按 1 计，
//!    只作为平局裁决：使用方已确认“换场可接受”，所以目标是把“离开本场地”的人次
//!    压到最少，而不是一味减少换场、转而叫更多空闲队。
//!
//! 建图：
//!
//! ```text
//! 源点 →(容量2)→ 比赛 →(容量1, 场地/远征费)→（执裁者,日期,时段）槽点
//!      槽点 →(容量1, 0)→ 执裁者 →(容量1, 凸成本)→ 汇点
//! ```
//!
//! 槽点容量 1 同时保证“同一时段只裁一场”；比赛到槽点的边是否合法由
//! [`eligible_relaxed`] 判定（本队、学院、时段、远征软规则）。远征的判定由
//! [`expedition`] 完成：**当天本队比赛在另一赛区、或当天没比赛但本队不在该赛区**，
//! 才算远征。若本队当天就在该赛区比赛（哪怕是跨区来的），去同一赛区执裁不算远征，
//! 这是“已经在那儿、不额外跨区”的口径。

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

use crate::model::{Model, Placement};
use crate::referee::pairing::{eligible_relaxed, expedition};
use crate::referee::{AssignIndex, Builder};

#[derive(Clone, Copy)]
struct Edge {
    to: usize,
    rev: usize,
    cap: i32,
    cost: i64,
}

fn add_edge(graph: &mut [Vec<Edge>], from: usize, to: usize, cap: i32, cost: i64) {
    let forward_rev = graph[to].len();
    let backward_rev = graph[from].len();
    graph[from].push(Edge {
        to,
        rev: forward_rev,
        cap,
        cost,
    });
    graph[to].push(Edge {
        to: from,
        rev: backward_rev,
        cap: 0,
        cost: -cost,
    });
}

/// Dijkstra + 势能的最小费用流；返回实际流量。
///
/// 初始费用非负（远征费、场地费、凸成本都不小于 0），势能从 0 开始即可；
/// 每次增广后用最短路更新势能，残量网络上的约化费用保持非负。
fn min_cost_flow(graph: &mut [Vec<Edge>], source: usize, sink: usize, limit: i32) -> i32 {
    let node_count = graph.len();
    let mut potential = vec![0i64; node_count];
    let mut flow = 0i32;

    while flow < limit {
        let mut dist = vec![i64::MAX; node_count];
        let mut previous_node = vec![usize::MAX; node_count];
        let mut previous_edge = vec![0usize; node_count];
        let mut heap = BinaryHeap::new();

        dist[source] = 0;
        heap.push(Reverse((0i64, source)));
        while let Some(Reverse((current, node))) = heap.pop() {
            if current != dist[node] {
                continue;
            }
            for (index, edge) in graph[node].iter().enumerate() {
                if edge.cap <= 0 {
                    continue;
                }
                let next = current + edge.cost + potential[node] - potential[edge.to];
                if next < dist[edge.to] {
                    dist[edge.to] = next;
                    previous_node[edge.to] = node;
                    previous_edge[edge.to] = index;
                    heap.push(Reverse((next, edge.to)));
                }
            }
        }

        if dist[sink] == i64::MAX {
            break;
        }
        for node in 0..node_count {
            if dist[node] != i64::MAX {
                potential[node] += dist[node];
            }
        }

        let mut add = limit - flow;
        let mut node = sink;
        while node != source {
            let parent = previous_node[node];
            if parent == usize::MAX {
                add = 0;
                break;
            }
            add = add.min(graph[parent][previous_edge[node]].cap);
            node = parent;
        }
        if add <= 0 {
            break;
        }

        let mut node = sink;
        while node != source {
            let parent = previous_node[node];
            let index = previous_edge[node];
            graph[parent][index].cap -= add;
            let reverse = graph[parent][index].rev;
            graph[node][reverse].cap += add;
            node = parent;
        }
        flow += add;
    }
    flow
}

/// 一次求解使用的费用。`load_weight == 0` 表示只做可行性/远征数探测，不压均摊。
struct Costs {
    /// 一次远征执裁的罚分。
    expedition: i64,
    /// 当天没比赛、本区空闲队来执裁的平局成本。
    idle: i64,
    /// 当天本队在另一个场地比赛、需要同区换场的平局成本。
    movement: i64,
    /// 均摊成本权重：第 k 场边际成本 `load_weight * (2k-1)`，累计 `load_weight * L^2`。
    load_weight: i64,
}

struct Solution {
    flow: i32,
    per_match: Vec<Vec<usize>>,
}

/// 建图并求解。`cap` 是每队最多执裁场次（硬约束）。
fn solve(
    model: &Model,
    assign: &[Option<Placement>],
    index: &AssignIndex,
    cap: i32,
    costs: &Costs,
) -> Solution {
    let match_count = model.matches.len();
    let team_count = model.teams.len();
    let total_sessions: usize = model.days.iter().map(|day| day.sessions.len()).sum();
    let assigned: Vec<usize> = model
        .matches
        .iter()
        .filter(|m| assign[m.id].is_some())
        .map(|m| m.id)
        .collect();
    let limit: i32 = (assigned.len() * 2) as i32;

    if team_count == 0 || total_sessions == 0 || limit == 0 {
        return Solution {
            flow: 0,
            per_match: vec![Vec::new(); match_count],
        };
    }

    let mut day_offset = vec![0usize; model.days.len()];
    let mut cursor = 0usize;
    for (day, value) in model.days.iter().enumerate() {
        day_offset[day] = cursor;
        cursor += value.sessions.len();
    }

    let slot_count = team_count * total_sessions;
    let match_base = 1usize;
    let slot_base = match_base + match_count;
    let team_base = slot_base + slot_count;
    let sink = team_base + team_count;
    let mut graph: Vec<Vec<Edge>> = vec![Vec::new(); sink + 1];

    for &match_id in &assigned {
        add_edge(&mut graph, 0, match_base + match_id, 2, 0);
    }

    // 空集合：同一时段只裁一场由槽点容量保证，不靠 occupied 预过滤。
    let empty = HashSet::new();
    for &match_id in &assigned {
        let Some(placement) = assign[match_id] else {
            continue;
        };
        let venue_zone = model.venues[placement.venue].zone;
        for team in 0..team_count {
            if !eligible_relaxed(model, assign, index, match_id, team, &empty) {
                continue;
            }
            let slot =
                slot_base + team * total_sessions + day_offset[placement.day] + placement.session;
            let cost = if expedition(model, assign, index, match_id, team) {
                costs.expedition
            } else {
                match index.team_day_match[team][placement.day] {
                    Some(own)
                        if assign[own]
                            .map(|own| own.venue == placement.venue)
                            .unwrap_or(false) =>
                    {
                        // 当天本队就在这块场地比赛：不产生额外移动。
                        0
                    }
                    Some(_) => costs.movement,
                    None => {
                        // eligible_relaxed 已过滤掉“本队不在本赛区且当天无比赛”的远征，
                        // 走到这里的是本区空闲队。
                        debug_assert_eq!(model.teams[team].zone, venue_zone);
                        costs.idle
                    }
                }
            };
            add_edge(&mut graph, match_base + match_id, slot, 1, cost);
        }
    }

    for team in 0..team_count {
        for session in 0..total_sessions {
            add_edge(
                &mut graph,
                slot_base + team * total_sessions + session,
                team_base + team,
                1,
                0,
            );
        }
    }

    for team in 0..team_count {
        if costs.load_weight == 0 {
            if cap > 0 {
                add_edge(&mut graph, team_base + team, sink, cap, 0);
            }
        } else {
            for unit in 0..cap.max(0) {
                // 第 unit+1 场的边际成本：load_weight * (2*unit + 1)，累计 load_weight * L^2。
                let marginal = costs.load_weight * (2 * i64::from(unit) + 1);
                add_edge(&mut graph, team_base + team, sink, 1, marginal);
            }
        }
    }

    let flow = min_cost_flow(&mut graph, 0, sink, limit);

    let mut per_match = vec![Vec::new(); match_count];
    let slot_team = |slot: usize| (slot - slot_base) / total_sessions;
    for &match_id in &assigned {
        for edge in &graph[match_base + match_id] {
            if edge.cap == 0 && edge.to >= slot_base && edge.to < team_base {
                per_match[match_id].push(slot_team(edge.to));
            }
        }
    }

    Solution { flow, per_match }
}

fn expedition_count(
    model: &Model,
    assign: &[Option<Placement>],
    index: &AssignIndex,
    per_match: &[Vec<usize>],
) -> i32 {
    let mut count = 0;
    for m in &model.matches {
        for team in &per_match[m.id] {
            if expedition(model, assign, index, m.id, *team) {
                count += 1;
            }
        }
    }
    count
}

/// 给一场比赛挑标签：远征 > 同区换场 > 空闲队 > 同场地互裁。
fn label_for(
    model: &Model,
    assign: &[Option<Placement>],
    index: &AssignIndex,
    match_id: usize,
    referees: &[usize],
) -> &'static str {
    let Some(placement) = assign[match_id] else {
        return "互裁";
    };
    let venue_zone = model.venues[placement.venue].zone;
    let mut label = "互裁";
    for referee in referees {
        if expedition(model, assign, index, match_id, *referee) {
            return "远征";
        }
        match index.team_day_match[*referee][placement.day] {
            Some(own)
                if assign[own]
                    .map(|own| own.venue == placement.venue)
                    .unwrap_or(false) => {}
            Some(_) => label = "兜底",
            None => {
                if model.teams[*referee].zone != venue_zone {
                    return "远征";
                }
                if label == "互裁" {
                    label = "空闲队";
                }
            }
        }
    }
    label
}

/// 全量编排：对已排期的每一场比赛同时选 2 名裁判。
pub fn assign(model: &Model, assign: &[Option<Placement>], index: &AssignIndex) -> Builder {
    let mut builder = Builder::new(model.matches.len(), model.teams.len());
    let team_count = model.teams.len();
    let total: i32 = model
        .matches
        .iter()
        .filter(|m| assign[m.id].is_some())
        .count() as i32
        * 2;
    let max_per_team: i32 = model
        .days
        .iter()
        .map(|day| day.sessions.len())
        .sum::<usize>() as i32;
    if total == 0 || team_count == 0 || max_per_team == 0 {
        return builder;
    }

    // 第一层：只压远征，求出全局最少的远征人次 E*。
    let probe_costs = Costs {
        expedition: 1,
        idle: 0,
        movement: 0,
        load_weight: 0,
    };
    let probe = solve(model, assign, index, max_per_team, &probe_costs);
    let min_expeditions = expedition_count(model, assign, index, &probe.per_match);
    let complete = probe.flow == total;

    // 第二层：在远征不超过 E* 的前提下，二分最小的“每队最大场次”。
    let mut best_cap = max_per_team;
    if complete {
        let mut low = ((total + team_count as i32 - 1) / team_count as i32).max(0);
        let mut high = max_per_team;
        while low < high {
            let mid = low + (high - low) / 2;
            let candidate = solve(model, assign, index, mid, &probe_costs);
            let feasible = candidate.flow == total
                && expedition_count(model, assign, index, &candidate.per_match) == min_expeditions;
            if feasible {
                high = mid;
            } else {
                low = mid + 1;
            }
        }
        best_cap = low;
    }

    // 第三层：在最小最大场次下压方差，再把“离开本场地”的人次压到最少。
    //
    // 费用数量级：
    //   均摊成本上界 = load_weight * total^2；
    //   场地成本上界 = 2 * total（逐条上界，留足余量）；
    //   远征费 > 两者之和，保证“多一次远征”永远不可能被均摊/场地收益抵消。
    let total_i64 = i64::from(total);
    let load_weight = 2 * total_i64 + 1;
    let non_expedition_bound = load_weight
        .saturating_mul(total_i64)
        .saturating_mul(total_i64)
        .saturating_add(2 * total_i64);
    let final_costs = Costs {
        expedition: non_expedition_bound.saturating_add(1),
        idle: 1,
        movement: 1,
        load_weight,
    };
    debug_assert!(final_costs.expedition > non_expedition_bound);

    let mut solution = solve(model, assign, index, best_cap, &final_costs);
    if solution.flow < total {
        // 理论上不会发生：best_cap 已由可行性二分给出。留一条退路，宁可少压均摊。
        solution = solve(model, assign, index, max_per_team, &final_costs);
    }
    debug_assert!(
        !complete || expedition_count(model, assign, index, &solution.per_match) == min_expeditions,
        "远征费没有压住其余成本：远征数 {}，预期 {}",
        expedition_count(model, assign, index, &solution.per_match),
        min_expeditions
    );

    for m in &model.matches {
        let referees = solution.per_match[m.id].clone();
        let label = label_for(model, assign, index, m.id, &referees);
        builder.add(m.id, referees.clone(), label);
        if referees.len() < 2 && builder.reasons[m.id].is_none() {
            builder.reasons[m.id] = Some("该时段找不到满足学院、时段与远征限制的裁判".to_string());
        }
    }
    builder
}
