//! 兜底排期：逐日贪心失败时（通常是"每天必须精确排满"的极限档位），
//! 用轮转法把每个小组拆成"每队每轮恰好一场"的轮次，再把轮次分到日期。
//!
//! 轮转法保证队内不双赛，代价是轮次不可拆分，跨赛区优化能力弱于贪心；
//! 因此只在贪心排不出完整赛程时启用，并优先把跨赛区多的轮次放到周末。
//!
//! 分日采用"按天推进"：每天给每个小组各挑一轮，好处是同一天里各组的赛区占用
//! 能一起权衡，不会出现前面的组把某个赛区的位置吃光、后面的组无处可放。

use std::collections::HashMap;

use crate::model::{MatchDef, Model, Placement, SplitMix64};

/// 圆桌轮转法：返回每轮的配对（每支队伍每轮至多一场）。
fn rounds_for(teams: &[usize]) -> Vec<Vec<(usize, usize)>> {
    let mut slots: Vec<Option<usize>> = teams.iter().map(|team| Some(*team)).collect();
    if slots.len() % 2 == 1 {
        slots.push(None);
    }
    let count = slots.len();
    if count < 2 {
        return Vec::new();
    }
    let mut rounds = Vec::with_capacity(count - 1);
    let mut arrangement = slots;
    for _ in 0..count - 1 {
        let mut round = Vec::new();
        for index in 0..count / 2 {
            if let (Some(left), Some(right)) = (arrangement[index], arrangement[count - 1 - index])
            {
                round.push((left, right));
            }
        }
        rounds.push(round);
        // 固定第一个位置，其余轮转。
        let last = arrangement.pop().expect("队伍列表非空");
        arrangement.insert(1, last);
    }
    rounds
}

pub fn plan(model: &Model) -> Option<Vec<Option<Placement>>> {
    for attempt in 0..40u64 {
        let mut rng = SplitMix64::new(0x5EED_5EED ^ attempt.wrapping_mul(0x9E37_79B9));
        if let Some(assign) = attempt_plan(model, &mut rng) {
            return Some(assign);
        }
    }
    None
}

fn attempt_plan(model: &Model, rng: &mut SplitMix64) -> Option<Vec<Option<Placement>>> {
    let day_count = model.days.len();
    let zone_count = model.zones.len();
    let mut match_of_pair: HashMap<(usize, usize), usize> = HashMap::new();
    for m in &model.matches {
        match_of_pair.insert((m.a.min(m.b), m.a.max(m.b)), m.id);
    }

    let zone_capacity: Vec<Vec<usize>> = model
        .days
        .iter()
        .map(|day| {
            let mut per_zone = vec![0usize; zone_count];
            for venue in &model.venues {
                per_zone[venue.zone] += day.sessions.len();
            }
            per_zone
        })
        .collect();
    let mut zone_used: Vec<Vec<usize>> = vec![vec![0usize; zone_count]; day_count];

    let mut assign: Vec<Option<Placement>> = vec![None; model.matches.len()];
    let mut used: Vec<Vec<Vec<bool>>> = model
        .days
        .iter()
        .map(|day| vec![vec![false; model.venues.len()]; day.sessions.len()])
        .collect();

    // 每个小组待安排的轮次（用比赛 id 列表表示）。
    let mut pending: Vec<Vec<Vec<usize>>> = Vec::with_capacity(model.groups.len());
    for group in &model.groups {
        let rounds = rounds_for(&group.teams);
        if rounds.len() > day_count {
            return None;
        }
        let mut lists = Vec::with_capacity(rounds.len());
        for round in rounds {
            let mut ids = Vec::with_capacity(round.len());
            for (a, b) in round {
                ids.push(*match_of_pair.get(&(a.min(b), a.max(b)))?);
            }
            lists.push(ids);
        }
        pending.push(lists);
    }

    for day in 0..day_count {
        // 先处理"本轮选择更受限"的组，避免把困难局面留到最后。
        let mut group_order: Vec<usize> = (0..model.groups.len())
            .filter(|group| !pending[*group].is_empty())
            .collect();
        group_order.sort_by_key(|group| {
            let scarce = pending[*group]
                .iter()
                .map(|round| same_zone_pressure(model, round))
                .max()
                .unwrap_or(0);
            std::cmp::Reverse(scarce)
        });

        for group in group_order {
            let mut scored: Vec<(i64, usize)> = pending[group]
                .iter()
                .enumerate()
                .map(|(position, round)| {
                    (
                        round_penalty(model, round, day, &zone_used, &zone_capacity, rng),
                        position,
                    )
                })
                .collect();
            scored.sort();

            let mut committed = false;
            for (_, position) in scored.into_iter().take(4) {
                let round = pending[group][position].clone();
                let used_backup = used.clone();
                let zone_backup = zone_used.clone();
                let mut ok = true;
                for match_id in &round {
                    match place_match(
                        model,
                        &mut used,
                        &mut zone_used,
                        day,
                        &model.matches[*match_id],
                    ) {
                        Some(placement) => assign[*match_id] = Some(placement),
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok {
                    pending[group].remove(position);
                    committed = true;
                    break;
                }
                used = used_backup;
                zone_used = zone_backup;
                for match_id in &round {
                    assign[*match_id] = None;
                }
            }
            if !committed {
                return None;
            }
        }
    }

    if assign.iter().all(|item| item.is_some()) {
        Some(assign)
    } else {
        None
    }
}

fn same_zone_pressure(model: &Model, round: &[usize]) -> usize {
    let mut per_zone = vec![0usize; model.zones.len()];
    for match_id in round {
        let m = &model.matches[*match_id];
        if !m.cross {
            per_zone[model.teams[m.a].zone] += 1;
        }
    }
    per_zone.into_iter().max().unwrap_or(0)
}

/// 估算"把这一轮放到这一天"的代价：超容量、跨区落到计分日都要罚。
fn round_penalty(
    model: &Model,
    round: &[usize],
    day: usize,
    zone_used: &[Vec<usize>],
    zone_capacity: &[Vec<usize>],
    rng: &mut SplitMix64,
) -> i64 {
    let cross = round.iter().filter(|id| model.matches[**id].cross).count();
    let mut same_per_zone = vec![0usize; model.zones.len()];
    for match_id in round {
        let m = &model.matches[*match_id];
        if !m.cross {
            same_per_zone[model.teams[m.a].zone] += 1;
        }
    }

    let mut penalty = 0i64;
    if cross > 0 && model.days[day].scored {
        penalty += 1000;
    }
    let mut free_for_cross = 0usize;
    for zone in 0..model.zones.len() {
        let projected = zone_used[day][zone] + same_per_zone[zone];
        if projected > zone_capacity[day][zone] {
            penalty += 500 * (projected - zone_capacity[day][zone]) as i64;
        } else {
            free_for_cross += zone_capacity[day][zone] - projected;
        }
    }
    if free_for_cross < cross {
        penalty += 500 * (cross - free_for_cross) as i64;
    }
    let total_capacity: usize = zone_capacity[day].iter().sum();
    let total_used: usize = zone_used[day].iter().sum();
    let overflow = (total_used + round.len()).saturating_sub(total_capacity);
    penalty += 500 * overflow as i64;
    penalty += rng.below(3) as i64;
    penalty
}

#[allow(clippy::needless_range_loop)]
fn place_match(
    model: &Model,
    used: &mut [Vec<Vec<bool>>],
    zone_used: &mut [Vec<usize>],
    day: usize,
    m: &MatchDef,
) -> Option<Placement> {
    // 同赛区比赛只能用本赛区场地；跨赛区比赛挑剩余位置更多的赛区。
    let mut zones: Vec<usize> = m.allowed_zones.clone();
    zones.sort_by_key(|zone| {
        let capacity = model
            .venues
            .iter()
            .filter(|venue| venue.zone == *zone)
            .count()
            * model.days[day].sessions.len();
        std::cmp::Reverse(capacity.saturating_sub(zone_used[day][*zone]))
    });

    for zone in zones {
        let mut fallback: Option<Placement> = None;
        for session in 0..model.days[day].sessions.len() {
            for venue in 0..model.venues.len() {
                if model.venues[venue].zone != zone {
                    continue;
                }
                if used[day][session][venue] || !model.venues[venue].supports(m.group) {
                    continue;
                }
                let placement = Placement {
                    day,
                    session,
                    venue,
                };
                let busy = (0..model.days[day].sessions.len()).any(|other| used[day][other][venue]);
                if busy {
                    used[day][session][venue] = true;
                    zone_used[day][zone] += 1;
                    return Some(placement);
                }
                if fallback.is_none() {
                    fallback = Some(placement);
                }
            }
        }
        if let Some(placement) = fallback {
            used[day][placement.session][placement.venue] = true;
            zone_used[day][zone] += 1;
            return Some(placement);
        }
    }
    None
}
