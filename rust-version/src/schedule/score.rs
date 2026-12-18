//! 评分：某队在计分日（默认周五）跨赛区 n 次，记 n^exponent 分，越低越优。

use crate::model::{Model, Placement};

#[derive(Clone, Debug)]
pub struct ScoreEvent {
    pub match_id: usize,
    pub team: usize,
    pub day: usize,
    pub nth: u32,
    pub cumulative: u64,
    pub increment: u64,
}

#[derive(Clone, Debug, Default)]
pub struct ScoreDetail {
    pub total: u64,
    pub counts: Vec<u32>,
    pub points: Vec<u64>,
    pub events: Vec<ScoreEvent>,
    /// 计分日跨赛区的总人次。
    pub cross_total: u32,
    /// 落在计分日、且产生计分的比赛场次。
    pub scored_matches: u32,
}

impl ScoreDetail {
    pub fn events_for(&self, match_id: usize) -> impl Iterator<Item = &ScoreEvent> {
        self.events
            .iter()
            .filter(move |event| event.match_id == match_id)
    }
}

pub fn evaluate(model: &Model, assign: &[Option<Placement>]) -> ScoreDetail {
    let exponent = model.options.exponent.max(1);
    let mut detail = ScoreDetail {
        counts: vec![0; model.teams.len()],
        points: vec![0; model.teams.len()],
        ..Default::default()
    };

    for m in &model.matches {
        let Some(placement) = assign[m.id] else {
            continue;
        };
        let day = &model.days[placement.day];
        if !day.scored {
            continue;
        }
        let venue = &model.venues[placement.venue];
        let mut scored_here = false;
        for team_id in [m.a, m.b] {
            if model.teams[team_id].zone == venue.zone {
                continue;
            }
            detail.counts[team_id] += 1;
            let nth = detail.counts[team_id];
            let cumulative = (nth as u64).pow(exponent);
            let previous = ((nth - 1) as u64).pow(exponent);
            detail.events.push(ScoreEvent {
                match_id: m.id,
                team: team_id,
                day: placement.day,
                nth,
                cumulative,
                increment: cumulative - previous,
            });
            detail.cross_total += 1;
            scored_here = true;
        }
        if scored_here {
            detail.scored_matches += 1;
        }
    }

    detail.points = detail
        .counts
        .iter()
        .map(|count| (*count as u64).pow(exponent))
        .collect();
    detail.total = detail.points.iter().sum();
    detail
}

/// 理论下界，取两层估计的较大者：
///
/// 1. 组级容量：非计分日容量吸不下的比赛只能落在计分日，跨赛区部分尽量均摊；
/// 2. 队级鸽笼：某队有 `cross` 场跨区、只有 `clean_cross_days` 个"允许跨区且不计分"
///    的日期，每天最多一场，所以至少 `max(0, cross - clean_cross_days)` 场跨区落在
///    计分日。同赛区的这些"被迫场"不可能由同一场跨区比赛满足（一场跨区比赛每区
///    只有一队），因此计分日跨区场数至少是各赛区被迫场数之和的最大值；又因为一场
///    跨区比赛只产生一个客队人次，评分 `Σ n^4 ≥ 计分日跨区场数`，所以这个场数也
///    是评分下界。
pub fn lower_bound(model: &Model) -> u64 {
    let exponent = model.options.exponent.max(1);
    let mut total = 0u64;

    for group in &model.groups {
        let team_count = group.teams.len();
        if team_count == 0 {
            continue;
        }
        let group_matches = team_count * (team_count - 1) / 2;
        let mut non_scored_capacity = 0usize;
        let mut cross_capacity = 0usize;
        for day in &model.days {
            let venues = model
                .venues
                .iter()
                .filter(|venue| venue.supports(group.id))
                .count();
            let capacity = (day.sessions.len() * venues).min(team_count / 2);
            if !day.scored {
                non_scored_capacity += capacity;
            }
            if day.allow_cross {
                cross_capacity += day.sessions.len() * venues;
            }
        }
        let forced = group_matches.saturating_sub(non_scored_capacity);
        let same_zone = model
            .matches
            .iter()
            .filter(|m| m.group == group.id && !m.cross)
            .count();
        let cross = model
            .matches
            .iter()
            .filter(|m| m.group == group.id && m.cross)
            .count()
            .min(cross_capacity);
        let forced_cross = forced.saturating_sub(same_zone).min(cross);
        if forced_cross == 0 {
            continue;
        }
        let quotient = (forced_cross / team_count) as u64;
        let remainder = (forced_cross % team_count) as u64;
        total += remainder * (quotient + 1).pow(exponent)
            + (team_count as u64 - remainder) * quotient.pow(exponent);
    }

    // 队级鸽笼：每队“必须落在计分日”的跨区场数。
    let clean_cross_days = model
        .days
        .iter()
        .filter(|day| day.allow_cross && !day.scored)
        .count();
    let mut forced_total = 0u64;
    let mut per_zone = vec![0u64; model.zones.len()];
    for team in &model.teams {
        let cross = model
            .matches
            .iter()
            .filter(|m| (m.a == team.id || m.b == team.id) && m.cross)
            .count();
        let forced = cross.saturating_sub(clean_cross_days) as u64;
        if forced == 0 {
            continue;
        }
        forced_total += forced;
        if let Some(slot) = per_zone.get_mut(team.zone) {
            *slot += forced;
        }
    }
    // 一场计分日跨区比赛最多覆盖两个“被迫人次”（每区一队）。
    let forced_matches = forced_total.div_ceil(2);
    // 同一赛区的被迫场不可能共用一场跨区比赛，取各赛区之和的最大值。
    let zone_matches = per_zone.into_iter().max().unwrap_or(0);
    total.max(forced_matches).max(zone_matches)
}
