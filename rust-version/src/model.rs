//! 领域模型：赛区、场地、队伍、小组、日期时段、对阵与排期位置。
//!
//! 该模块不依赖 IO，便于单元测试与黄金快照。

use crate::error::AppError;

pub const WEEKDAY_LABELS: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];

#[derive(Clone, Debug)]
pub struct Options {
    /// 计分星期：该天的跨赛区比赛计入出行成本（0=周一 … 6=周日）。
    pub weekday: u8,
    /// 允许跨赛区比赛的星期（默认周六、周日）。
    pub weekend_days: Vec<u8>,
    /// 评分指数：某队 n 次跨区记 n^exponent 分。
    pub exponent: u32,
    /// 随机种子，默认 0，保证同输入同输出。
    pub seed: u64,
    /// 重启次数：用不同平局打破重复贪心，取评分最优。
    pub restarts: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            weekday: 4,
            weekend_days: vec![5, 6],
            exponent: 4,
            seed: 0,
            restarts: 20,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Zone {
    pub id: usize,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Venue {
    pub id: usize,
    pub name: String,
    pub zone: usize,
    /// 该场地可承接的小组 id；为空表示不限。
    pub groups: Vec<usize>,
}

impl Venue {
    pub fn supports(&self, group: usize) -> bool {
        self.groups.is_empty() || self.groups.contains(&group)
    }
}

#[derive(Clone, Debug)]
pub struct Session {
    pub name: String,
    pub start: String,
    pub end: String,
    pub start_min: u32,
    pub end_min: u32,
}

#[derive(Clone, Debug)]
pub struct Day {
    pub index: usize,
    pub date: String,
    pub label: String,
    pub weekday: u8,
    /// 该日是否允许跨赛区比赛（周末）。
    pub allow_cross: bool,
    /// 该日是否计入出行成本（默认为周五）。
    pub scored: bool,
    pub sessions: Vec<Session>,
}

impl Day {
    pub fn weekday_label(&self) -> &'static str {
        WEEKDAY_LABELS[(self.weekday as usize).min(6)]
    }
}

#[derive(Clone, Debug)]
pub struct Team {
    pub id: usize,
    pub name: String,
    pub zone: usize,
    pub group: usize,
    /// 所属学院（可多个，如联队）；与对阵双方任一学院重合即不得互相执裁。
    /// 空列表表示未填写、不参与该约束。
    pub college: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Group {
    pub id: usize,
    pub name: String,
    pub teams: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct MatchDef {
    pub id: usize,
    pub group: usize,
    pub a: usize,
    pub b: usize,
    /// 可承办该场比赛的赛区（两队所属赛区去重）。
    pub allowed_zones: Vec<usize>,
    pub cross: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub day: usize,
    pub session: usize,
    pub venue: usize,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub name: String,
    pub zones: Vec<Zone>,
    pub venues: Vec<Venue>,
    pub teams: Vec<Team>,
    pub groups: Vec<Group>,
    pub days: Vec<Day>,
    pub matches: Vec<MatchDef>,
    pub options: Options,
    /// 配置校验阶段的非致命提示（如跨区比赛将落到计分日），由主程序打印。
    pub warnings: Vec<String>,
}

impl Model {
    pub fn zone_name(&self, zone: usize) -> &str {
        self.zones
            .get(zone)
            .map(|z| z.name.as_str())
            .unwrap_or("未知赛区")
    }

    pub fn team_name(&self, team: usize) -> &str {
        self.teams
            .get(team)
            .map(|t| t.name.as_str())
            .unwrap_or("未知队伍")
    }

    pub fn group_name(&self, group: usize) -> &str {
        self.groups
            .get(group)
            .map(|g| g.name.as_str())
            .unwrap_or("未知小组")
    }

    pub fn venue_name(&self, venue: usize) -> &str {
        self.venues
            .get(venue)
            .map(|v| v.name.as_str())
            .unwrap_or("未知场地")
    }

    pub fn match_label(&self, mid: usize) -> String {
        match self.matches.get(mid) {
            Some(m) => format!("{} vs {}", self.team_name(m.a), self.team_name(m.b)),
            None => format!("比赛 #{}", mid),
        }
    }

    /// 该场地当天是否已有比赛（用于互裁聚类的加分项）。
    pub fn venue_has_match(
        &self,
        day: usize,
        venue: usize,
        slots: &[Vec<Vec<Option<usize>>>],
    ) -> bool {
        slots
            .get(day)
            .map(|sessions| {
                sessions
                    .iter()
                    .any(|row| row.get(venue).map(|c| c.is_some()).unwrap_or(false))
            })
            .unwrap_or(false)
    }
}

/// 解析 `YYYY-MM-DD`，返回 (年, 月, 日)。
pub fn parse_iso_date(text: &str) -> Result<(i32, u32, u32), AppError> {
    let trimmed = text.trim();
    let parts: Vec<&str> = trimmed.split('-').collect();
    if parts.len() != 3 {
        return Err(AppError::with_hint(
            format!("比赛日期格式不正确：{}", text),
            "请使用 YYYY-MM-DD，例如 2026-03-06",
        ));
    }
    let year: i32 = parts[0].parse().map_err(|_| {
        AppError::with_hint(format!("比赛日期年份不正确：{}", text), "请使用 YYYY-MM-DD")
    })?;
    let month: u32 = parts[1].parse().map_err(|_| {
        AppError::with_hint(format!("比赛日期月份不正确：{}", text), "请使用 YYYY-MM-DD")
    })?;
    let day: u32 = parts[2].parse().map_err(|_| {
        AppError::with_hint(
            format!("比赛日期「日」不正确：{}", text),
            "请使用 YYYY-MM-DD",
        )
    })?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return Err(AppError::with_hint(
            format!("比赛日期不存在：{}", text),
            "请检查月份与日期，例如 2 月只有 28 或 29 天",
        ));
    }
    Ok((year, month, day))
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// 星期计算（Sakamoto 公式），返回 0=周一 … 6=周日。
pub fn iso_weekday(year: i32, month: u32, day: u32) -> u8 {
    const TABLE: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let year = if month < 3 { year - 1 } else { year };
    let index = (month as usize - 1).min(11);
    let raw = (year + year / 4 - year / 100 + year / 400 + TABLE[index] + day as i32) % 7;
    // Sakamoto 返回 0=周日，这里转成 0=周一。
    ((raw + 6) % 7) as u8
}

pub fn format_date(year: i32, month: u32, day: u32) -> String {
    format!("{:04}-{:02}-{:02}", year, month, day)
}

/// 解析 `HH:MM` 为分钟数。
pub fn parse_hhmm(text: &str) -> Result<u32, AppError> {
    let trimmed = text.trim();
    let mut parts = trimmed.split(':');
    let hour = parts
        .next()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .ok_or_else(|| {
            AppError::with_hint(
                format!("时间格式不正确：{}", text),
                "请使用 HH:MM，例如 19:00",
            )
        })?;
    let minute = parts
        .next()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .ok_or_else(|| {
            AppError::with_hint(
                format!("时间格式不正确：{}", text),
                "请使用 HH:MM，例如 19:00",
            )
        })?;
    if hour > 23 || minute > 59 {
        return Err(AppError::with_hint(
            format!("时间超出范围：{}", text),
            "小时需在 0-23、分钟需在 0-59 之间",
        ));
    }
    Ok(hour * 60 + minute)
}

/// 确定性伪随机数（SplitMix64），避免引入 rand 依赖。
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// 返回 [0, bound) 的整数；bound 为 0 时返回 0。
    pub fn below(&mut self, bound: u64) -> u64 {
        if bound == 0 {
            0
        } else {
            self.next_u64() % bound
        }
    }
}
