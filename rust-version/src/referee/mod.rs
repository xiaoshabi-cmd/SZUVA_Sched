//! 义务裁判编排：所有比赛一次性交给最小费用流全局求解，再做规则终检。

pub mod flow;
pub mod pairing;

use std::collections::HashSet;

use crate::model::{Model, Placement};

#[derive(Clone, Debug)]
pub struct Unfilled {
    pub match_id: usize,
    pub missing: usize,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct RefereeResult {
    pub per_match: Vec<Vec<usize>>,
    pub source: Vec<&'static str>,
    pub loads: Vec<u32>,
    pub unfilled: Vec<Unfilled>,
    pub total_assignments: u32,
}

impl RefereeResult {
    pub fn min_load(&self) -> u32 {
        self.loads.iter().copied().min().unwrap_or(0)
    }

    pub fn max_load(&self) -> u32 {
        self.loads.iter().copied().max().unwrap_or(0)
    }
}

/// 队伍 → 当天参加的比赛，用于判定"执裁者当天是否本队有比赛"。
pub struct AssignIndex {
    pub team_day_match: Vec<Vec<Option<usize>>>,
}

impl AssignIndex {
    pub fn build(model: &Model, assign: &[Option<Placement>]) -> Self {
        let mut team_day_match = vec![vec![None; model.days.len()]; model.teams.len()];
        for m in &model.matches {
            if let Some(placement) = assign[m.id] {
                team_day_match[m.a][placement.day] = Some(m.id);
                team_day_match[m.b][placement.day] = Some(m.id);
            }
        }
        Self { team_day_match }
    }
}

/// 收集编排结果的中间结构。
pub struct Builder {
    pub per_match: Vec<Vec<usize>>,
    pub source: Vec<&'static str>,
    pub loads: Vec<u32>,
    pub reasons: Vec<Option<String>>,
}

impl Builder {
    pub fn new(match_count: usize, team_count: usize) -> Self {
        Self {
            per_match: vec![Vec::new(); match_count],
            source: vec![""; match_count],
            loads: vec![0; team_count],
            reasons: vec![None; match_count],
        }
    }

    pub fn add(&mut self, match_id: usize, referees: Vec<usize>, source: &'static str) {
        for referee in referees {
            if self.per_match[match_id].contains(&referee) {
                continue;
            }
            self.per_match[match_id].push(referee);
            self.loads[referee] += 1;
        }
        if !self.per_match[match_id].is_empty() {
            self.source[match_id] = source;
        }
    }
}

pub fn assign_all(model: &Model, assign: &[Option<Placement>]) -> RefereeResult {
    let index = AssignIndex::build(model, assign);
    let mut builder = flow::assign(model, assign, &index);
    // 最后一道校验：费用流已按规则建边，这里只做兜底，防止回归时输出无效安排。
    enforce_rules(model, assign, &index, &mut builder);

    let mut unfilled = Vec::new();
    for m in &model.matches {
        if builder.per_match[m.id].len() < 2 {
            let reason = builder.reasons[m.id]
                .clone()
                .unwrap_or_else(|| "该时段合格裁判不足".to_string());
            unfilled.push(Unfilled {
                match_id: m.id,
                missing: 2 - builder.per_match[m.id].len(),
                reason,
            });
            if builder.source[m.id].is_empty() {
                builder.source[m.id] = "待定";
            }
        }
    }
    let total_assignments = builder.per_match.iter().map(|list| list.len() as u32).sum();

    RefereeResult {
        per_match: builder.per_match,
        source: builder.source,
        loads: builder.loads,
        unfilled,
        total_assignments,
    }
}

/// 最后一道校验：不满足规则就撤下该场裁判，而不是输出无效安排。
fn enforce_rules(
    model: &Model,
    assign: &[Option<Placement>],
    index: &AssignIndex,
    builder: &mut Builder,
) -> usize {
    let mut removed = 0usize;
    let mut occupied: HashSet<(usize, usize, usize)> = HashSet::new();

    for m in &model.matches {
        let Some(placement) = assign[m.id] else {
            continue;
        };
        let mut valid = Vec::new();
        for referee in builder.per_match[m.id].clone() {
            if referee == m.a || referee == m.b {
                builder.reasons[m.id] = Some("不能执裁本队比赛".to_string());
                removed += 1;
                continue;
            }
            if pairing::same_college(&model.teams[referee].college, &model.teams[m.a].college)
                || pairing::same_college(&model.teams[referee].college, &model.teams[m.b].college)
            {
                builder.reasons[m.id] = Some("与对阵双方同学院".to_string());
                removed += 1;
                continue;
            }
            if !pairing::eligible_relaxed(model, assign, index, m.id, referee, &occupied) {
                builder.reasons[m.id] =
                    Some("时段冲突，或本队当日有异校区比赛不能远征".to_string());
                removed += 1;
                continue;
            }
            if occupied.contains(&(referee, placement.day, placement.session)) {
                builder.reasons[m.id] = Some("同一时段已被安排执裁另一场".to_string());
                removed += 1;
                continue;
            }
            occupied.insert((referee, placement.day, placement.session));
            valid.push(referee);
        }
        valid.truncate(2);
        if valid.len() != builder.per_match[m.id].len() {
            for referee in builder.per_match[m.id].iter() {
                if !valid.contains(referee) {
                    builder.loads[*referee] = builder.loads[*referee].saturating_sub(1);
                }
            }
        }
        builder.per_match[m.id] = valid;
    }
    removed
}
