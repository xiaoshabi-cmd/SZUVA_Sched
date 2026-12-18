//! 当日最大匹配修补：把已排场次挪到空槽，腾出位置接纳更多对阵。
//!
//! 按序贪心得到的是"极大匹配"，剩余对阵里常出现 A-D、B-C 与 D-B 这种结构，
//! 只要先把其中一场挪到别的空时段，就能多排一场。这里做一层深度为 1 的替换。
//!
//! `allow_cross` 按小组给出：计分日只放行"跨区比赛塞不进后续周末"的小组。

use crate::model::{Model, Placement};
use crate::schedule::greedy::State;
use crate::schedule::{find_free_slot, slot_compatible};

pub fn augment(
    model: &Model,
    day: usize,
    allow_cross: &[bool],
    limit: usize,
    state: &mut State,
) -> usize {
    let mut placed = 0usize;
    loop {
        if placed >= limit {
            break;
        }
        let mut progress = false;
        for m in &model.matches {
            if state.assign[m.id].is_some() {
                continue;
            }
            if m.cross && !allow_cross[m.group] {
                continue;
            }
            if state.team_day[m.a][day] || state.team_day[m.b][day] {
                continue;
            }
            if let Some(placement) = find_free_slot(model, day, m, &state.slot) {
                state.place(m, placement);
                placed += 1;
                progress = true;
                continue;
            }
            if let Some((occupied, occupant, free)) = find_swap(model, day, m, state) {
                state.slot[day][free.session][free.venue] = Some(occupant);
                state.slot[day][occupied.session][occupied.venue] = None;
                state.assign[occupant] = Some(free);
                state.place(m, occupied);
                placed += 1;
                progress = true;
            }
        }
        if !progress {
            break;
        }
    }
    placed
}

/// 跨日搬迁修复：逐日贪心排不下的比赛，尝试把它挤进某天，
/// 必要时把挡路的那场挪到别的日期（同一天内或跨天），用于容量极紧的赛程。
pub fn cross_day(model: &Model, state: &mut State) -> usize {
    let mut fixed = 0usize;
    let mut progress = true;
    while progress {
        progress = false;
        for m in &model.matches {
            if state.assign[m.id].is_some() {
                continue;
            }
            let Some(placement) = place_with_chain(model, state, m) else {
                continue;
            };
            state.place(m, placement);
            fixed += 1;
            progress = true;
        }
    }
    fixed
}

fn place_with_chain(
    model: &Model,
    state: &mut State,
    m: &crate::model::MatchDef,
) -> Option<Placement> {
    for day in 0..model.days.len() {
        if m.cross && !model.days[day].allow_cross {
            continue;
        }
        if state.team_day[m.a][day] || state.team_day[m.b][day] {
            continue;
        }
        for session in 0..model.days[day].sessions.len() {
            for venue in 0..model.venues.len() {
                if !slot_compatible(model, m, venue) {
                    continue;
                }
                let target = Placement {
                    day,
                    session,
                    venue,
                };
                match state.slot[day][session][venue] {
                    None => return Some(target),
                    Some(occupant) => {
                        let blocker = &model.matches[occupant];
                        let from = state.assign[occupant]?;
                        if let Some(alternative) = find_alternative(model, state, blocker, from) {
                            relocate(state, blocker, from, alternative);
                            return Some(target);
                        }
                    }
                }
            }
        }
    }
    None
}

/// 为挡路的比赛找一个不冲突的位置；允许同一天内的其他时段，也允许换到别的日期。
fn find_alternative(
    model: &Model,
    state: &State,
    m: &crate::model::MatchDef,
    from: Placement,
) -> Option<Placement> {
    for day in 0..model.days.len() {
        if m.cross && !model.days[day].allow_cross {
            continue;
        }
        if day != from.day && (state.team_day[m.a][day] || state.team_day[m.b][day]) {
            continue;
        }
        for session in 0..model.days[day].sessions.len() {
            if day == from.day && session == from.session {
                continue;
            }
            for venue in 0..model.venues.len() {
                if day == from.day && session == from.session && venue == from.venue {
                    continue;
                }
                if state.slot[day][session][venue].is_some() {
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
    }
    None
}

fn relocate(state: &mut State, m: &crate::model::MatchDef, from: Placement, to: Placement) {
    state.slot[from.day][from.session][from.venue] = None;
    state.team_day[m.a][from.day] = false;
    state.team_day[m.b][from.day] = false;
    state.slot[to.day][to.session][to.venue] = Some(m.id);
    state.team_day[m.a][to.day] = true;
    state.team_day[m.b][to.day] = true;
    state.assign[m.id] = Some(to);
    state.last_day[m.a] = Some(to.day);
    state.last_day[m.b] = Some(to.day);
}

/// 找一个"已占用但该场可用"的时段，并把占用者挪到当天另一个空时段。
fn find_swap(
    model: &Model,
    day: usize,
    m: &crate::model::MatchDef,
    state: &State,
) -> Option<(Placement, usize, Placement)> {
    let sessions = model.days.get(day)?.sessions.len();
    let venues = model.venues.len();
    for session in 0..sessions {
        for venue in 0..venues {
            let Some(occupant) = state.slot[day][session][venue] else {
                continue;
            };
            if !slot_compatible(model, m, venue) {
                continue;
            }
            let moved = &model.matches[occupant];
            for other_session in 0..sessions {
                if other_session == session {
                    continue;
                }
                for other_venue in 0..venues {
                    if state.slot[day][other_session][other_venue].is_some() {
                        continue;
                    }
                    if !slot_compatible(model, moved, other_venue) {
                        continue;
                    }
                    return Some((
                        Placement {
                            day,
                            session,
                            venue,
                        },
                        occupant,
                        Placement {
                            day,
                            session: other_session,
                            venue: other_venue,
                        },
                    ));
                }
            }
        }
    }
    None
}
