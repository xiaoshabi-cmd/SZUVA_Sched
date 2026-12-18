//! 排期主流程：逐日贪心 + 多轮重启取最优 + 评分与下界。

pub mod greedy;
pub mod repair;
pub mod rounds;
pub mod score;

use crate::error::AppError;
use crate::model::{MatchDef, Model, Placement, SplitMix64};

#[derive(Clone, Debug)]
pub struct ScheduleResult {
    pub assign: Vec<Option<Placement>>,
    pub detail: score::ScoreDetail,
    pub restarts_run: u32,
    pub lower_bound: u64,
    /// 需要提醒用户的口径偏差（例如轮转法兜底把跨区比赛排到了计分日）。
    pub warnings: Vec<String>,
}

/// 该场地能否承接该场比赛（小组白名单 + 赛区归属）。
pub fn slot_compatible(model: &Model, m: &MatchDef, venue: usize) -> bool {
    let venue_ref = &model.venues[venue];
    venue_ref.supports(m.group) && m.allowed_zones.contains(&venue_ref.zone)
}

/// 在指定日期里寻找第一个可用的空时段。
#[allow(clippy::needless_range_loop)]
pub fn find_free_slot(
    model: &Model,
    day: usize,
    m: &MatchDef,
    slots: &[Vec<Vec<Option<usize>>>],
) -> Option<Placement> {
    let sessions = model.days.get(day)?.sessions.len();
    for session in 0..sessions {
        for venue in 0..model.venues.len() {
            if slots[day][session][venue].is_some() {
                continue;
            }
            if !slot_compatible(model, m, venue) {
                continue;
            }
            return Some(Placement {
                day,
                session,
                venue,
            });
        }
    }
    None
}

/// 把同一天、同一赛区里"各占一个场地"的两场比赛并到同一场地。
/// 不改变日期与时段，只换场地，因此不影响出行分；收益是互裁成立、裁判有解。
pub fn pair_venues(model: &Model, assign: &mut [Option<Placement>]) {
    for day in 0..model.days.len() {
        let session_count = model.days[day].sessions.len();
        let mut per_venue: Vec<Vec<(usize, usize)>> = vec![Vec::new(); model.venues.len()];
        for m in &model.matches {
            if let Some(placement) = assign[m.id] {
                if placement.day == day {
                    per_venue[placement.venue].push((placement.session, m.id));
                }
            }
        }

        let mut moved = true;
        while moved {
            moved = false;
            'search: for first in 0..model.venues.len() {
                if per_venue[first].len() != 1 {
                    continue;
                }
                let (first_session, _) = per_venue[first][0];
                for second in 0..model.venues.len() {
                    if second == first
                        || per_venue[second].len() != 1
                        || model.venues[second].zone != model.venues[first].zone
                    {
                        continue;
                    }
                    let (session, match_id) = per_venue[second][0];
                    if session == first_session || session >= session_count {
                        continue;
                    }
                    let m = &model.matches[match_id];
                    if !model.venues[first].supports(m.group)
                        || !m.allowed_zones.contains(&model.venues[first].zone)
                    {
                        continue;
                    }
                    if per_venue[first].iter().any(|(used, _)| *used == session) {
                        continue;
                    }
                    assign[match_id] = Some(Placement {
                        day,
                        session,
                        venue: first,
                    });
                    per_venue[first].push((session, match_id));
                    per_venue[second].clear();
                    moved = true;
                    break 'search;
                }
            }
        }

        // 同日同赛区若有多场都挤在同一个时段，错开一场到另一时段：
        // 这样即便没能并到同一场地，场上球队也能互相当裁判（规则允许同日同赛区不同时段）。
        if session_count >= 2 {
            for zone in 0..model.zones.len() {
                let singles: Vec<usize> = (0..model.venues.len())
                    .filter(|venue| {
                        model.venues[*venue].zone == zone && per_venue[*venue].len() == 1
                    })
                    .collect();
                for pair in singles.windows(2) {
                    let (left_session, _) = per_venue[pair[0]][0];
                    let (right_session, right_match) = per_venue[pair[1]][0];
                    if left_session != right_session {
                        continue;
                    }
                    let alternative = (0..session_count).find(|session| *session != left_session);
                    let Some(alternative) = alternative else {
                        continue;
                    };
                    let venue = pair[1];
                    // 该场地当天只有这一场，另一个时段必然空闲。
                    assign[right_match] = Some(Placement {
                        day,
                        session: alternative,
                        venue,
                    });
                    per_venue[venue] = vec![(alternative, right_match)];
                }
            }
        }
    }
}

/// 把落在计分日的跨区比赛搬到允许跨区日的空位，降低计分日跨区人次。
///
/// 只调整日期/时段/场地，不改配对；每一步都检查目标日不是计分日、该场两队
/// 当天都没有别的比赛、目标场地支持该小组且在该场允许的赛区内、时段空闲。
/// 因此只会让评分变好或不变，不会破坏硬约束。返回实际搬动的场数。
pub fn relocate_cross(model: &Model, assign: &mut [Option<Placement>]) -> usize {
    let day_count = model.days.len();
    let venue_count = model.venues.len();
    if day_count == 0 || venue_count == 0 {
        return 0;
    }

    let mut team_day = vec![vec![0usize; day_count]; model.teams.len()];
    let mut day_matches = vec![0usize; day_count];
    let mut slot_used: Vec<Vec<Vec<bool>>> = model
        .days
        .iter()
        .map(|day| vec![vec![false; venue_count]; day.sessions.len()])
        .collect();
    for m in &model.matches {
        let Some(placement) = assign[m.id] else {
            continue;
        };
        day_matches[placement.day] += 1;
        slot_used[placement.day][placement.session][placement.venue] = true;
        team_day[m.a][placement.day] += 1;
        team_day[m.b][placement.day] += 1;
    }

    // 当前各队的计分日跨区人次，用来按“可减少的分数”排序：
    // 从 2 次降到 1 次收益 15 分，从 1 次降到 0 次只有 1 分。
    let exponent = model.options.exponent.max(1);
    let mut scored_counts = vec![0u32; model.teams.len()];
    for m in &model.matches {
        let Some(placement) = assign[m.id] else {
            continue;
        };
        if !m.cross || !model.days[placement.day].scored {
            continue;
        }
        let venue_zone = model.venues[placement.venue].zone;
        let away = if model.teams[m.a].zone != venue_zone {
            m.a
        } else {
            m.b
        };
        scored_counts[away] += 1;
    }

    let mut candidates: Vec<(usize, u64)> = Vec::new();
    for m in &model.matches {
        let Some(placement) = assign[m.id] else {
            continue;
        };
        if !m.cross || !model.days[placement.day].scored {
            continue;
        }
        let venue_zone = model.venues[placement.venue].zone;
        let away = if model.teams[m.a].zone != venue_zone {
            m.a
        } else {
            m.b
        };
        let count = u64::from(scored_counts[away]);
        let previous = count.saturating_sub(1);
        let gain = count.pow(exponent) - previous.pow(exponent);
        candidates.push((m.id, gain));
    }
    candidates.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));

    let mut moved = 0usize;
    for (match_id, _) in candidates {
        let Some(current) = assign[match_id] else {
            continue;
        };
        let Some(target) = find_cross_target(
            model,
            &team_day,
            &slot_used,
            &day_matches,
            match_id,
            current,
        ) else {
            continue;
        };
        let m = &model.matches[match_id];
        team_day[m.a][current.day] -= 1;
        team_day[m.b][current.day] -= 1;
        team_day[m.a][target.day] += 1;
        team_day[m.b][target.day] += 1;
        slot_used[current.day][current.session][current.venue] = false;
        slot_used[target.day][target.session][target.venue] = true;
        day_matches[current.day] -= 1;
        day_matches[target.day] += 1;
        assign[match_id] = Some(target);
        moved += 1;
    }

    moved
}

/// 给一场计分日跨区比赛找目标位置：优先当天场次少、离原日期近的允许跨区日。
#[allow(clippy::needless_range_loop)]
fn find_cross_target(
    model: &Model,
    team_day: &[Vec<usize>],
    slot_used: &[Vec<Vec<bool>>],
    day_matches: &[usize],
    match_id: usize,
    current: Placement,
) -> Option<Placement> {
    let m = &model.matches[match_id];
    let mut days: Vec<usize> = (0..model.days.len())
        .filter(|day| {
            *day != current.day && model.days[*day].allow_cross && !model.days[*day].scored
        })
        .collect();
    days.sort_by_key(|day| {
        (
            day_matches[*day],
            (*day as isize - current.day as isize).unsigned_abs(),
            *day,
        )
    });

    for day in days {
        if team_day[m.a][day] > 0 || team_day[m.b][day] > 0 {
            continue;
        }
        for session in 0..model.days[day].sessions.len() {
            for venue in 0..model.venues.len() {
                if slot_used[day][session][venue] || !slot_compatible(model, m, venue) {
                    continue;
                }
                return Some(Placement {
                    day,
                    session,
                    venue,
                });
            }
        }
    }
    None
}

pub fn plan(model: &Model) -> Result<ScheduleResult, AppError> {
    let lower_bound = score::lower_bound(model);
    let restarts = model.options.restarts.max(1);
    let mut best: Option<(u64, Vec<Option<Placement>>, score::ScoreDetail)> = None;
    let mut best_partial: Option<(usize, Vec<usize>)> = None;
    let mut attempts = 0u32;

    for restart in 0..restarts {
        attempts += 1;
        let seed = model
            .options
            .seed
            .wrapping_add((restart as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut rng = SplitMix64::new(seed);

        let assign = match greedy::run(model, &mut rng) {
            Ok(assign) => Some(assign),
            Err(mut failure) => {
                // 容量极紧时逐日贪心会剩下几场，用跨日搬迁再抢救一次。
                repair::cross_day(model, &mut failure.state);
                if failure.state.assign.iter().all(|item| item.is_some()) {
                    Some(failure.state.assign)
                } else {
                    let placed = failure
                        .state
                        .assign
                        .iter()
                        .filter(|item| item.is_some())
                        .count();
                    let keep = best_partial
                        .as_ref()
                        .map(|(count, _)| placed > *count)
                        .unwrap_or(true);
                    if keep {
                        let unplaced: Vec<usize> = model
                            .matches
                            .iter()
                            .filter(|m| failure.state.assign[m.id].is_none())
                            .map(|m| m.id)
                            .collect();
                        best_partial = Some((placed, unplaced));
                    }
                    None
                }
            }
        };

        if let Some(mut assign) = assign {
            // 贪心/修补完成后先把计分日跨区挪到周末空位，再参与多轮比较。
            relocate_cross(model, &mut assign);
            let detail = score::evaluate(model, &assign);
            let better = best
                .as_ref()
                .map(|(total, _, _)| detail.total < *total)
                .unwrap_or(true);
            if better {
                best = Some((detail.total, assign, detail));
            }
            if let Some((total, _, _)) = &best {
                if *total <= lower_bound {
                    break;
                }
            }
        }
    }

    // 贪心全部失败时，用轮转法兜底：它能保证极限档位也排出完整赛程，
    // 代价是轮次不可拆，跨赛区优化不如贪心，甚至可能把跨区比赛排到计分日。
    let mut used_fallback = false;
    if best.is_none() {
        if let Some(mut assign) = rounds::plan(model) {
            // 轮转法按轮次分日，容易把跨区轮次落在计分日；这里再按单场重定位一次。
            relocate_cross(model, &mut assign);
            let detail = score::evaluate(model, &assign);
            best = Some((detail.total, assign, detail));
            used_fallback = true;
        }
    }

    // 生成阶段更关注排得完与出行分，这里再做一次"裁判友好"整理：
    // 把同一天、同一赛区里两场各占一个场地的比赛并到同一场地，
    // 形成"同一场地两个时段"，互裁就能直接成立。
    if let Some((_, assign, _)) = best.as_mut() {
        pair_venues(model, assign);
    }
    let best = best.map(|(_, assign, _)| {
        let detail = score::evaluate(model, &assign);
        (detail.total, assign, detail)
    });

    if let Some((_, assign, detail)) = best {
        let mut warnings = Vec::new();
        if used_fallback {
            let violations = model
                .matches
                .iter()
                .filter(|m| {
                    m.cross
                        && assign[m.id]
                            .map(|p| model.days[p.day].scored)
                            .unwrap_or(false)
                })
                .count();
            if violations > 0 {
                warnings.push(format!(
                    "日期与场地过紧，已改用轮转法兜底：{violations} 场跨赛区比赛落在计分日，评分因此不为 0"
                ));
            } else {
                warnings.push("日期与场地过紧，已改用轮转法兜底生成赛程".to_string());
            }
        }
        return Ok(ScheduleResult {
            assign,
            detail,
            restarts_run: attempts,
            lower_bound,
            warnings,
        });
    }

    let unplaced = best_partial.map(|(_, list)| list).unwrap_or_default();
    let samples: Vec<String> = unplaced
        .iter()
        .take(3)
        .map(|id| model.match_label(*id))
        .collect();
    let detail_text = if samples.is_empty() {
        String::new()
    } else {
        format!("，例如 {}", samples.join("、"))
    };
    Err(AppError::with_hint(
        format!(
            "排不出完整赛程：还有 {} 场比赛找不到位置{}",
            unplaced.len(),
            detail_text
        ),
        "请增加比赛日期、时段或场地；若跨赛区比赛较多，请把更多星期加入 options.weekendDays",
    ))
}
