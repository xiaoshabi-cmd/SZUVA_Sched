//! 裁判资格判定：学院、时段、远征软规则。
//!
//! 具体分配由 `flow` 模块的全量最小费用流完成；这里只提供建边所需的判定函数。

use std::collections::HashSet;

use crate::model::{Model, Placement};
use crate::referee::AssignIndex;

/// 两支队伍是否同学院：双方都填写了 college 且**存在任一相同学院**才算
/// （联队可属于多个学院）。任一方未填写（空列表）则不参与该约束。
pub fn same_college(left: &[String], right: &[String]) -> bool {
    !left.is_empty() && !right.is_empty() && left.iter().any(|one| right.contains(one))
}

/// 该执裁安排是否属于"远征"（软规则）：执裁地点在自队当日比赛赛区
/// （当日有比赛时）或本队赛区（当日无比赛时）之外。
pub fn expedition(
    model: &Model,
    assign: &[Option<Placement>],
    index: &AssignIndex,
    match_id: usize,
    referee: usize,
) -> bool {
    let Some(placement) = assign[match_id] else {
        return false;
    };
    let venue_zone = model.venues[placement.venue].zone;
    match index.team_day_match[referee][placement.day] {
        Some(own_match) => assign[own_match]
            .map(|own| model.venues[own.venue].zone != venue_zone)
            .unwrap_or(false),
        None => model.teams[referee].zone != venue_zone,
    }
}

/// 软规则放宽档：赛区内找不到裁判时允许**远征**到其他赛区执裁，
/// 但本队当日不得有异校区比赛（避免自己跨区比赛还要再跨区执裁）。
/// 其余约束（不执裁本队、同学院、时段错开、同一时段只裁一场）不变。
pub fn eligible_relaxed(
    model: &Model,
    assign: &[Option<Placement>],
    index: &AssignIndex,
    match_id: usize,
    referee: usize,
    occupied: &HashSet<(usize, usize, usize)>,
) -> bool {
    let m = &model.matches[match_id];
    if referee == m.a || referee == m.b {
        return false;
    }
    let own = &model.teams[referee].college;
    if same_college(own, &model.teams[m.a].college) || same_college(own, &model.teams[m.b].college)
    {
        return false;
    }
    let Some(placement) = assign[match_id] else {
        return false;
    };
    if occupied.contains(&(referee, placement.day, placement.session)) {
        return false;
    }
    match index.team_day_match[referee][placement.day] {
        Some(own_match) => {
            let Some(own_placement) = assign[own_match] else {
                return false;
            };
            // 时段必须与自队比赛错开。
            if own_placement.session == placement.session {
                return false;
            }
            let own_zone = model.venues[own_placement.venue].zone;
            let venue_zone = model.venues[placement.venue].zone;
            // 同赛区执裁照旧；远征的前提是本队当日没有异校区比赛。
            own_zone == venue_zone || !model.matches[own_match].cross
        }
        // 当日无本队比赛：天然满足"无异校区比赛"，任何赛区都可远征。
        None => true,
    }
}
