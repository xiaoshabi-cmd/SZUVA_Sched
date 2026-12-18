//! 配置解析：宽容 JSON（支持 // 与 /* */ 注释、尾逗号）、默认值填充与可行性预检。

use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// `college` 字段宽容解析：接受单个字符串或字符串数组，统一为列表。
fn string_or_list<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(value) => Ok(vec![value]),
        OneOrMany::Many(values) => Ok(values),
    }
}

use crate::error::AppError;
use crate::model::*;

pub fn load(path: &Path) -> Result<Model, AppError> {
    let bytes = std::fs::read(path).map_err(|err| {
        AppError::with_hint(
            format!("无法读取配置文件「{}」：{}", path.display(), err),
            "请确认文件存在且有读取权限；中文或带空格的文件名也可以直接使用",
        )
    })?;
    let text = String::from_utf8(bytes).map_err(|_| {
        AppError::with_hint(
            "配置文件不是 UTF-8 编码，无法读取",
            "请用 UTF-8 保存；Windows 记事本请在“另存为”里把编码选为 UTF-8",
        )
    })?;
    parse_str(&text)
}

pub fn parse_str(text: &str) -> Result<Model, AppError> {
    let cleaned = preprocess(text);
    if cleaned.trim().is_empty() {
        return Err(AppError::with_hint(
            "配置文件是空的",
            "运行 sched --init 生成示例配置后照着改",
        ));
    }
    let raw: RawProject = serde_json::from_str(&cleaned).map_err(|err| {
        AppError::with_hint(
            format!(
                "配置文件格式有误（第 {} 行第 {} 列）：{}",
                err.line(),
                err.column(),
                err
            ),
            "请检查这一行附近的引号、冒号与括号；本工具已支持 // 注释和末尾多余的逗号",
        )
    })?;
    build(raw)
}

fn build(raw: RawProject) -> Result<Model, AppError> {
    if raw.groups.is_empty() {
        return Err(AppError::with_hint(
            "还没有分组",
            "请在 groups 里写出已经确定的小组，每组至少 2 支队伍",
        ));
    }

    // ---------- 赛区 ----------
    let mut zones: Vec<Zone> = Vec::new();
    let mut zone_lookup: HashMap<String, usize> = HashMap::new();
    for (index, raw_zone) in raw.zones.iter().enumerate() {
        let name = raw_zone.name.as_deref().unwrap_or("").trim().to_string();
        if name.is_empty() {
            return Err(AppError::with_hint(
                format!("第 {} 个赛区没有名称", index + 1),
                "请为每个赛区写 name，例如 \"name\": \"粤海\"",
            ));
        }
        if zone_lookup.contains_key(&name) {
            return Err(AppError::with_hint(
                format!("赛区名称重复：{}", name),
                "每个赛区的 name 必须唯一，队伍的 zone 靠它来对应",
            ));
        }
        zone_lookup.insert(name.clone(), zones.len());
        zones.push(Zone {
            id: zones.len(),
            name,
        });
    }

    // ---------- 分组与队伍 ----------
    let mut groups: Vec<Group> = Vec::new();
    let mut group_lookup: HashMap<String, usize> = HashMap::new();
    let mut teams: Vec<Team> = Vec::new();
    let mut team_lookup: HashMap<String, usize> = HashMap::new();

    for (index, raw_group) in raw.groups.iter().enumerate() {
        let name = raw_group
            .name
            .as_deref()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| format!("第{}组", index + 1));
        if group_lookup.contains_key(&name) {
            return Err(AppError::with_hint(
                format!("小组名称重复：{}", name),
                "每个小组的 name 必须唯一",
            ));
        }
        if raw_group.teams.len() < 2 {
            return Err(AppError::with_hint(
                format!("「{}」只有 {} 支队伍", name, raw_group.teams.len()),
                "单循环至少需要 2 支队伍才能产生对阵",
            ));
        }
        let group_id = groups.len();
        let mut team_ids = Vec::new();
        for raw_team in &raw_group.teams {
            let team_name = raw_team.name.trim();
            if team_name.is_empty() {
                return Err(AppError::with_hint(
                    format!("「{}」里有队伍没有名称", name),
                    "请为每支队伍写 name",
                ));
            }
            if team_lookup.contains_key(team_name) {
                return Err(AppError::with_hint(
                    format!("队伍名称重复：{}", team_name),
                    "队伍名全局唯一，义务裁判统计与赛程表都靠它区分",
                ));
            }
            let zone_key = raw_team.zone.trim();
            let zone_id = *zone_lookup.get(zone_key).ok_or_else(|| {
                AppError::with_hint(
                    format!("「{}」的赛区「{}」不存在", team_name, zone_key),
                    "请检查 zones 里是否写了这个赛区，注意名称要完全一致",
                )
            })?;
            let team_id = teams.len();
            let mut college = raw_team.college.clone();
            college.retain(|value| !value.trim().is_empty());
            for value in &mut college {
                *value = value.trim().to_string();
            }
            teams.push(Team {
                id: team_id,
                name: team_name.to_string(),
                zone: zone_id,
                group: group_id,
                college,
            });
            team_lookup.insert(team_name.to_string(), team_id);
            team_ids.push(team_id);
        }
        group_lookup.insert(name.clone(), group_id);
        groups.push(Group {
            id: group_id,
            name,
            teams: team_ids,
        });
    }

    // ---------- 场地 ----------
    let mut venues: Vec<Venue> = Vec::new();
    for (zone_id, raw_zone) in raw.zones.iter().enumerate() {
        for raw_venue in &raw_zone.venues {
            let (name, group_names) = match raw_venue {
                RawVenue::Name(name) => (name.clone(), Vec::new()),
                RawVenue::Detail(detail) => (detail.name.clone(), detail.groups.clone()),
            };
            let name = name.trim();
            if name.is_empty() {
                return Err(AppError::with_hint(
                    format!("赛区「{}」里有场地没有名称", zones[zone_id].name),
                    "请为每个场地写 name",
                ));
            }
            let mut group_ids = Vec::new();
            for group_name in group_names {
                let key = group_name.trim();
                let group_id = group_lookup.get(key).ok_or_else(|| {
                    AppError::with_hint(
                        format!("场地「{}」指定了不存在的小组「{}」", name, key),
                        "venue.groups 里只能写 groups 中已有的小组名称；不写表示该场地不限小组",
                    )
                })?;
                group_ids.push(*group_id);
            }
            venues.push(Venue {
                id: venues.len(),
                name: name.to_string(),
                zone: zone_id,
                groups: group_ids,
            });
        }
    }
    if venues.is_empty() {
        return Err(AppError::with_hint(
            "还没有任何场地",
            "请在 zones[].venues 里写出可用场地，例如 \"venues\": [\"粤海1号场\"]",
        ));
    }

    // ---------- 日期与时段 ----------
    let mut raw_days: Vec<(String, Day)> = Vec::new();
    let mut seen_dates: HashSet<String> = HashSet::new();
    for (index, raw_date) in raw.dates.iter().enumerate() {
        let (year, month, day) = parse_iso_date(&raw_date.date)?;
        let date_text = format_date(year, month, day);
        if !seen_dates.insert(date_text.clone()) {
            return Err(AppError::with_hint(
                format!("比赛日期重复：{}", date_text),
                "同一个日期只写一次，多个时段写在 sessions 数组里",
            ));
        }
        if raw_date.sessions.is_empty() {
            return Err(AppError::with_hint(
                format!("{} 没有比赛时段", date_text),
                "每个比赛日至少写一个 session，例如 {\"start\":\"19:00\",\"end\":\"20:30\"}",
            ));
        }
        let mut sessions: Vec<Session> = Vec::new();
        let mut seen_sessions: HashSet<(u32, u32)> = HashSet::new();
        for (session_index, raw_session) in raw_date.sessions.iter().enumerate() {
            let start_min = parse_hhmm(&raw_session.start)?;
            let end_min = parse_hhmm(&raw_session.end)?;
            if end_min <= start_min {
                return Err(AppError::with_hint(
                    format!(
                        "{} 的第 {} 个时段结束时间不晚于开始时间（{}-{}）",
                        date_text,
                        session_index + 1,
                        raw_session.start.trim(),
                        raw_session.end.trim()
                    ),
                    "请检查 start 与 end，例如 19:00-20:30",
                ));
            }
            if !seen_sessions.insert((start_min, end_min)) {
                return Err(AppError::with_hint(
                    format!(
                        "{} 存在重复时段：{}-{}",
                        date_text,
                        raw_session.start.trim(),
                        raw_session.end.trim()
                    ),
                    "同一天的多个时段不能完全相同",
                ));
            }
            let name = raw_session
                .name
                .as_deref()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| format!("第{}场", session_index + 1));
            sessions.push(Session {
                name,
                start: raw_session.start.trim().to_string(),
                end: raw_session.end.trim().to_string(),
                start_min,
                end_min,
            });
        }
        let weekday = iso_weekday(year, month, day);
        let label = raw_date
            .label
            .as_deref()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| format!("{}（{}）", date_text, WEEKDAY_LABELS[weekday as usize]));
        let placeholder = Day {
            index: 0,
            date: date_text.clone(),
            label,
            weekday,
            allow_cross: false,
            scored: false,
            sessions,
        };
        raw_days.push((
            format!("{:04}{:02}{:02}{:03}", year, month, day, index),
            placeholder,
        ));
    }

    if raw_days.is_empty() {
        return Err(AppError::with_hint(
            "还没有比赛日期",
            "请在 dates 里写出比赛日与时段，例如 3 个周五、周六、周日，每天 2 个时段",
        ));
    }

    raw_days.sort_by(|a, b| a.0.cmp(&b.0));
    let mut days: Vec<Day> = Vec::new();
    for (_, mut day) in raw_days {
        day.index = days.len();
        days.push(day);
    }

    // ---------- 选项 ----------
    let mut options = Options::default();
    if let Some(weekday) = raw.options.weekday {
        if weekday > 6 {
            return Err(AppError::with_hint(
                format!("options.weekday 超出范围：{}", weekday),
                "0 表示周一、6 表示周日；计分日默认 4（周五）",
            ));
        }
        options.weekday = weekday;
    }
    if let Some(weekend_days) = raw.options.weekend_days.as_ref() {
        let mut cleaned: Vec<u8> = Vec::new();
        for value in weekend_days {
            if *value > 6 {
                return Err(AppError::with_hint(
                    format!("options.weekendDays 里有超出范围的星期：{}", value),
                    "取值 0-6，0 表示周一、6 表示周日",
                ));
            }
            if !cleaned.contains(value) {
                cleaned.push(*value);
            }
        }
        options.weekend_days = cleaned;
    }
    if let Some(exponent) = raw.options.exponent {
        options.exponent = exponent.clamp(1, 8);
    }
    if let Some(seed) = raw.options.seed {
        options.seed = seed;
    }
    if let Some(restarts) = raw.options.restarts {
        options.restarts = restarts.clamp(1, 500);
    }

    for day in &mut days {
        day.scored = day.weekday == options.weekday;
        day.allow_cross = options.weekend_days.contains(&day.weekday);
    }

    // ---------- 对阵 ----------
    let mut matches: Vec<MatchDef> = Vec::new();
    for group in &groups {
        for left in 0..group.teams.len() {
            for right in (left + 1)..group.teams.len() {
                let a = group.teams[left];
                let b = group.teams[right];
                let zone_a = teams[a].zone;
                let zone_b = teams[b].zone;
                let allowed_zones = if zone_a == zone_b {
                    vec![zone_a]
                } else {
                    vec![zone_a, zone_b]
                };
                matches.push(MatchDef {
                    id: matches.len(),
                    group: group.id,
                    a,
                    b,
                    allowed_zones,
                    cross: zone_a != zone_b,
                });
            }
        }
    }

    let mut model = Model {
        name: raw
            .name
            .as_deref()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "赛事".to_string()),
        zones,
        venues,
        teams,
        groups,
        days,
        matches,
        options,
        warnings: Vec::new(),
    };

    validate(&mut model)?;
    Ok(model)
}

fn validate(model: &mut Model) -> Result<(), AppError> {
    let day_count = model.days.len();

    // 有队伍的赛区必须有能承接该小组的场地。
    for group in &model.groups {
        for team_id in &group.teams {
            let team = &model.teams[*team_id];
            let has_venue = model
                .venues
                .iter()
                .any(|venue| venue.zone == team.zone && venue.supports(group.id));
            if !has_venue {
                return Err(AppError::with_hint(
                    format!(
                        "赛区「{}」有「{}」的队伍，却没有可用的场地",
                        model.zone_name(team.zone),
                        group.name
                    ),
                    "请在该赛区的 venues 里补充场地，或用 venue.groups 把它列入该小组",
                ));
            }
        }
    }

    let cross_days = model.days.iter().filter(|day| day.allow_cross).count();
    let cross_day_names: Vec<&str> = model
        .options
        .weekend_days
        .iter()
        .map(|value| WEEKDAY_LABELS[(*value as usize).min(6)])
        .collect();
    let cross_day_text = if cross_day_names.is_empty() {
        "无".to_string()
    } else {
        cross_day_names.join("、")
    };

    for group in &model.groups {
        let size = group.teams.len();
        let per_team_matches = size - 1;
        if per_team_matches > day_count {
            let sample = model.team_name(group.teams[0]);
            return Err(AppError::with_hint(
                format!(
                    "「{}」每队要打 {} 场，但只有 {} 个比赛日（每队每天最多一场）",
                    sample, per_team_matches, day_count
                ),
                "请增加比赛日期，或把小组拆得更小、减少组内队伍数量",
            ));
        }
    }

    // 跨赛区比赛落在计分日是软规则（带罚分），所以这里只警告、不报错：
    // 每队跨区场数 ≤ 每队总场数 ≤ 比赛日数，按队而言总是排得下的。
    for team in &model.teams {
        let cross_count = model
            .matches
            .iter()
            .filter(|m| m.cross && (m.a == team.id || m.b == team.id))
            .count();
        if cross_count > cross_days {
            model.warnings.push(format!(
                "「{}」有 {} 场跨赛区比赛，但只有 {} 个允许跨赛区的比赛日（{}），将有跨区比赛落在计分日，评分因此不为 0",
                team.name, cross_count, cross_days, cross_day_text
            ));
        }
    }

    let cross_matches = model.matches.iter().filter(|m| m.cross).count();
    let cross_capacity: usize = model
        .days
        .iter()
        .filter(|day| day.allow_cross)
        .map(|day| day.sessions.len() * model.venues.len())
        .sum();
    if cross_matches > cross_capacity {
        model.warnings.push(format!(
            "跨赛区比赛 {} 场，允许跨赛区的日子只有 {} 个位置，超出部分将落在计分日，评分因此不为 0",
            cross_matches, cross_capacity
        ));
    }

    let total_capacity: usize = model
        .days
        .iter()
        .map(|day| day.sessions.len() * model.venues.len())
        .sum();
    if total_capacity < model.matches.len() {
        return Err(AppError::with_hint(
            format!(
                "场地与时段不够：需要安排 {} 场，但全部日期只有 {} 个比赛位置",
                model.matches.len(),
                total_capacity
            ),
            "请增加比赛日期、时段或场地",
        ));
    }

    Ok(())
}

/// 示例配置内容，供 `--init` 直接写出。
pub fn template() -> &'static str {
    include_str!("../examples/sample.json")
}

// ---------------- 宽容 JSON ----------------

fn preprocess(text: &str) -> String {
    let text = text.trim_start_matches('\u{feff}');
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut index = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    while index < chars.len() {
        let current = chars[index];
        if in_string {
            out.push(current);
            if escaped {
                escaped = false;
            } else if current == '\\' {
                escaped = true;
            } else if current == '"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if current == '"' {
            in_string = true;
            out.push(current);
            index += 1;
            continue;
        }
        if current == '/' && index + 1 < chars.len() && chars[index + 1] == '/' {
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
            continue;
        }
        if current == '/' && index + 1 < chars.len() && chars[index + 1] == '*' {
            index += 2;
            while index + 1 < chars.len() && !(chars[index] == '*' && chars[index + 1] == '/') {
                index += 1;
            }
            index = (index + 2).min(chars.len());
            continue;
        }
        out.push(current);
        index += 1;
    }
    strip_trailing_commas(&out)
}

fn strip_trailing_commas(chars: &[char]) -> String {
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut in_string = false;
    let mut escaped = false;
    for (index, current) in chars.iter().enumerate() {
        if in_string {
            out.push(*current);
            if escaped {
                escaped = false;
            } else if *current == '\\' {
                escaped = true;
            } else if *current == '"' {
                in_string = false;
            }
            continue;
        }
        if *current == '"' {
            in_string = true;
            out.push(*current);
            continue;
        }
        if *current == ',' {
            let mut look = index + 1;
            while look < chars.len() && chars[look].is_whitespace() {
                look += 1;
            }
            if look < chars.len() && (chars[look] == '}' || chars[look] == ']') {
                continue;
            }
        }
        out.push(*current);
    }
    out.into_iter().collect()
}

// ---------------- serde 原始结构 ----------------

#[derive(Deserialize)]
struct RawProject {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    zones: Vec<RawZone>,
    #[serde(default)]
    groups: Vec<RawGroup>,
    #[serde(default)]
    dates: Vec<RawDate>,
    #[serde(default)]
    options: RawOptions,
}

#[derive(Deserialize)]
struct RawZone {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    venues: Vec<RawVenue>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawVenue {
    Name(String),
    Detail(RawVenueDetail),
}

#[derive(Deserialize)]
struct RawVenueDetail {
    name: String,
    #[serde(default)]
    groups: Vec<String>,
}

#[derive(Deserialize)]
struct RawGroup {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    teams: Vec<RawTeam>,
}

#[derive(Deserialize)]
struct RawTeam {
    name: String,
    zone: String,
    /// 可选：所属学院（单个字符串或字符串数组），同学院队伍不互相执裁。
    #[serde(default, deserialize_with = "string_or_list")]
    college: Vec<String>,
}

#[derive(Deserialize)]
struct RawDate {
    date: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    sessions: Vec<RawSession>,
}

#[derive(Deserialize)]
struct RawSession {
    #[serde(default)]
    name: Option<String>,
    start: String,
    end: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawOptions {
    #[serde(default)]
    weekday: Option<u8>,
    #[serde(default, alias = "weekend_days", alias = "crossDays")]
    weekend_days: Option<Vec<u8>>,
    #[serde(default)]
    exponent: Option<u32>,
    #[serde(default)]
    seed: Option<u64>,
    #[serde(default)]
    restarts: Option<u32>,
}
