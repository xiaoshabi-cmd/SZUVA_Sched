//! 逐日贪心：每天按"松弛度 → 休息天数 → 星期偏好"挑场，排完再做一次当日修补。
//!
//! 两个关键配额，保证"排得完"而不只是"排得下"：
//! - 每日总配额：剩余场次 ÷ 剩余天数，避免前几天排满、后期无位可排；
//! - 同区配额：计分日（默认周五）只能排同赛区比赛，所以周末必须预留位置给
//!   那些"周五已经装不下"的同赛区比赛，否则跨赛区比赛会把周末占满。

use crate::model::{MatchDef, Model, Placement, SplitMix64};
use crate::schedule::{repair, slot_compatible};

#[derive(Debug)]
pub struct Failure {
    pub unplaced: Vec<usize>,
    pub state: State,
}

#[derive(Debug)]
pub struct State {
    pub assign: Vec<Option<Placement>>,
    pub team_day: Vec<Vec<bool>>,
    pub slot: Vec<Vec<Vec<Option<usize>>>>,
    pub remaining: Vec<usize>,
    pub last_day: Vec<Option<usize>>,
}

impl State {
    pub fn new(model: &Model) -> Self {
        let mut remaining = vec![0usize; model.teams.len()];
        for m in &model.matches {
            remaining[m.a] += 1;
            remaining[m.b] += 1;
        }
        Self {
            assign: vec![None; model.matches.len()],
            team_day: vec![vec![false; model.days.len()]; model.teams.len()],
            slot: model
                .days
                .iter()
                .map(|day| vec![vec![None; model.venues.len()]; day.sessions.len()])
                .collect(),
            remaining,
            last_day: vec![None; model.teams.len()],
        }
    }

    pub fn place(&mut self, m: &MatchDef, placement: Placement) {
        self.assign[m.id] = Some(placement);
        self.slot[placement.day][placement.session][placement.venue] = Some(m.id);
        self.team_day[m.a][placement.day] = true;
        self.team_day[m.b][placement.day] = true;
        self.remaining[m.a] = self.remaining[m.a].saturating_sub(1);
        self.remaining[m.b] = self.remaining[m.b].saturating_sub(1);
        self.last_day[m.a] = Some(placement.day);
        self.last_day[m.b] = Some(placement.day);
    }
}

#[allow(clippy::result_large_err)]
pub fn run(model: &Model, rng: &mut SplitMix64) -> Result<Vec<Option<Placement>>, Failure> {
    let mut state = State::new(model);
    // 同一小组同一天最多 floor(队数/2) 场，场地再多也吃不下。
    let group_cap: usize = model
        .groups
        .iter()
        .map(|group| group.teams.len() / 2)
        .sum::<usize>()
        .max(1);

    for day_index in 0..model.days.len() {
        let days_left = model.days.len() - day_index;
        let day_capacity = model.days[day_index].sessions.len() * model.venues.len();
        // 用累计目标而不是"剩余 ÷ 剩余天数向上取整"，后者每天都会多排一点，
        // 累积下来会把最后几个比赛日掏空。
        let remaining_total = state.assign.iter().filter(|item| item.is_none()).count();
        let quota = remaining_total.div_ceil(days_left).min(day_capacity);

        let same_left = model
            .matches
            .iter()
            .filter(|m| !m.cross && state.assign[m.id].is_none())
            .count();
        let future_same_capacity: usize = model.days[day_index + 1..]
            .iter()
            .filter(|day| !day.allow_cross)
            .map(|day| (day.sessions.len() * model.venues.len()).min(group_cap))
            .sum();
        let forced_same = same_left.saturating_sub(future_same_capacity);
        let same_quota = if model.days[day_index].allow_cross {
            let cross_days_left = model.days[day_index..]
                .iter()
                .filter(|day| day.allow_cross)
                .count()
                .max(1);
            forced_same.div_ceil(cross_days_left)
        } else {
            quota
        };

        // 按组配额：每组剩余场次 ÷ 剩余天数，保证每个小组都按节奏推进。
        // 缺少这一层时，全局配额会让某个组前期少排、后期超过"每天最多 floor(队数/2) 场"。
        let group_quota: Vec<usize> = model
            .groups
            .iter()
            .map(|group| {
                let left = model
                    .matches
                    .iter()
                    .filter(|m| m.group == group.id && state.assign[m.id].is_none())
                    .count();
                left.div_ceil(days_left).min(group.teams.len() / 2)
            })
            .collect();
        let mut placed_by_group = vec![0usize; model.groups.len()];
        let mut placed_today = 0usize;
        let mut placed_same = 0usize;

        loop {
            let cross_ok = cross_allowed_now(model, day_index, &state);
            // 计分日上有小组跨区溢出时，优先排跨区比赛（软规则的另一半）：
            // 同区比赛可以挪到后面的普通日子，计分日空位优先留给跨区，
            // 否则同区配额会把跨区比赛从周五挤走，剩到最后无处可排。
            let restrict_cross = !model.days[day_index].allow_cross
                && model.days[day_index].scored
                && cross_ok.iter().any(|&flag| flag);
            let restrict_same = placed_same < same_quota && !restrict_cross;
            let mut picked = pick_best(
                model,
                day_index,
                &state,
                rng,
                &cross_ok,
                restrict_same,
                restrict_cross,
                &group_quota,
                &placed_by_group,
            );
            if picked.is_none() && (restrict_same || restrict_cross) {
                picked = pick_best(
                    model,
                    day_index,
                    &state,
                    rng,
                    &cross_ok,
                    false,
                    false,
                    &group_quota,
                    &placed_by_group,
                );
            }

            match picked {
                Some((match_id, placement)) => {
                    let m = &model.matches[match_id];
                    let is_cross = m.cross;
                    let group = m.group;
                    state.place(m, placement);
                    placed_today += 1;
                    placed_by_group[group] += 1;
                    if !is_cross {
                        placed_same += 1;
                    }
                }
                None => break,
            }
        }

        let room = day_capacity.saturating_sub(placed_today);
        if room > 0 {
            let cross_ok = cross_allowed_now(model, day_index, &state);
            repair::augment(model, day_index, &cross_ok, room, &mut state);
        }
    }

    let unplaced: Vec<usize> = model
        .matches
        .iter()
        .filter(|m| state.assign[m.id].is_none())
        .map(|m| m.id)
        .collect();

    if unplaced.is_empty() {
        Ok(state.assign)
    } else {
        Err(Failure { unplaced, state })
    }
}

#[allow(clippy::too_many_arguments)]
fn pick_best(
    model: &Model,
    day_index: usize,
    state: &State,
    rng: &mut SplitMix64,
    cross_ok: &[bool],
    restrict_same: bool,
    restrict_cross: bool,
    group_quota: &[usize],
    placed_by_group: &[usize],
) -> Option<(usize, Placement)> {
    let mut best: Option<(i64, usize, Placement)> = None;
    for m in &model.matches {
        if state.assign[m.id].is_some() {
            continue;
        }
        if placed_by_group[m.group] >= group_quota[m.group] {
            continue;
        }
        if restrict_same && m.cross {
            continue;
        }
        if restrict_cross && !m.cross {
            continue;
        }
        if state.team_day[m.a][day_index] || state.team_day[m.b][day_index] {
            continue;
        }
        if m.cross && !cross_ok[m.group] {
            continue;
        }
        let base = base_cost(model, m, day_index, state);
        for session in 0..model.days[day_index].sessions.len() {
            for venue in 0..model.venues.len() {
                if state.slot[day_index][session][venue].is_some() {
                    continue;
                }
                if !slot_compatible(model, m, venue) {
                    continue;
                }
                let mut cost = base;
                let venue_used_today = model.venue_has_match(day_index, venue, &state.slot);
                if venue_used_today {
                    // 同场地当天已有比赛：更容易形成互裁配对。
                    cost -= 60;
                } else {
                    // 少开新场地：把比赛集中到已有场地的另一个时段，互裁才凑得齐裁判。
                    cost += 40;
                }
                let other_session = venue_used_today
                    && (0..model.days[day_index].sessions.len())
                        .any(|s| s != session && state.slot[day_index][s][venue].is_some());
                if other_session {
                    cost -= 10;
                }
                // 时段也要铺开，否则同一赛区的队伍全挤在一个时段，谁都没空执裁。
                let session_load = (0..model.venues.len())
                    .filter(|v| state.slot[day_index][session][*v].is_some())
                    .count();
                cost += session_load as i64 * 2;
                cost += rng.below(4) as i64;
                let better = match best {
                    Some((current, _, _)) => cost < current,
                    None => true,
                };
                if better {
                    best = Some((
                        cost,
                        m.id,
                        Placement {
                            day: day_index,
                            session,
                            venue,
                        },
                    ));
                }
            }
        }
    }
    best.map(|(_, match_id, placement)| (match_id, placement))
}

fn rest_days(last: Option<usize>, today: usize) -> i64 {
    match last {
        Some(day) => (today - day) as i64,
        None => today as i64 + 3,
    }
}

fn base_cost(model: &Model, m: &MatchDef, day_index: usize, state: &State) -> i64 {
    let days_left = (model.days.len() - day_index) as i64;
    let slack_a = days_left - state.remaining[m.a] as i64;
    let slack_b = days_left - state.remaining[m.b] as i64;
    // 越接近 0 越紧张，优先排；负数意味着还有余量。
    let slack = slack_a.min(slack_b).max(0);
    let rest = rest_days(state.last_day[m.a], day_index)
        .min(rest_days(state.last_day[m.b], day_index))
        .min(6);

    let mut cost = slack * 10 - rest * 2;
    if m.cross {
        if model.days[day_index].allow_cross {
            cost -= 4;
        } else {
            // 计分日跨赛区（软规则）：仅当该小组的跨区比赛塞不进
            // 后续允许跨区日时才会走到这里，罚分使其只作最后手段。
            cost += 300;
        }
    } else if model.days[day_index].allow_cross {
        // 周末优先跨区，但同区比赛仍可作为填充。
        cost += 3;
    }
    cost
}

/// 计分日（默认周五）原则上只排同赛区比赛，但这是**软规则**：
/// 当某个小组剩余的跨赛区比赛已经塞不进后面的允许跨区日时，
/// 仅放行该小组的跨赛区比赛落在计分日（base_cost 中的 +300 罚分
/// 保证了这只会作为最后手段发生，而不是把周五空位拿去塞跨区比赛）。
///
/// 放行仅限**计分日**：既不允许跨区、也不计分的普通日子绝不放行——
/// 跨区比赛排在那里既违背用户设定的出行规则，又不会计入评分。
///
/// 判定按小组独立进行：该小组剩余跨区场数 > 后续允许跨区日里
/// 该小组的实际承接容量（时段 × 可承接场地数，再受每日
/// floor(队数/2) 的上限约束）时，视为"塞不进"，放行。
fn cross_allowed_now(model: &Model, day_index: usize, state: &State) -> Vec<bool> {
    if model.days[day_index].allow_cross {
        return vec![true; model.groups.len()];
    }
    if !model.days[day_index].scored {
        return vec![false; model.groups.len()];
    }
    let future_capacity: Vec<usize> = model
        .groups
        .iter()
        .map(|group| {
            let venues = model
                .venues
                .iter()
                .filter(|venue| venue.supports(group.id))
                .count();
            model.days[day_index + 1..]
                .iter()
                .filter(|day| day.allow_cross)
                .map(|day| (day.sessions.len() * venues).min(group.teams.len() / 2))
                .sum()
        })
        .collect();
    let mut remaining_cross = vec![0usize; model.groups.len()];
    for m in &model.matches {
        if m.cross && state.assign[m.id].is_none() {
            remaining_cross[m.group] += 1;
        }
    }
    (0..model.groups.len())
        .map(|group| remaining_cross[group] > future_capacity[group])
        .collect()
}
