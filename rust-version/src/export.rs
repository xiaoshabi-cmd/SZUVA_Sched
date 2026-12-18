//! 导出三张工作表：赛程表（可打印）、赛程明细（可筛选）、裁判统计。

use std::path::Path;

use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError};

use crate::error::AppError;
use crate::model::{Model, Placement};
use crate::referee::RefereeResult;
use crate::schedule::ScheduleResult;

fn xlsx_error(err: XlsxError) -> AppError {
    AppError::with_hint(
        format!("写入 Excel 失败：{}", err),
        "请确认输出文件没有被 Excel/WPS 打开，且目标目录可写",
    )
}

fn title_format() -> Format {
    Format::new()
        .set_bold()
        .set_font_size(14.0)
        .set_align(FormatAlign::Center)
}

fn header_format() -> Format {
    Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xDCE6F1))
        .set_border(FormatBorder::Thin)
        .set_align(FormatAlign::Center)
        .set_text_wrap()
}

fn cell_format() -> Format {
    Format::new()
        .set_border(FormatBorder::Thin)
        .set_align(FormatAlign::Center)
        .set_text_wrap()
}

fn left_format() -> Format {
    Format::new()
        .set_border(FormatBorder::Thin)
        .set_align(FormatAlign::Left)
        .set_text_wrap()
}

fn day_format() -> Format {
    Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xF2F2F2))
        .set_border(FormatBorder::Thin)
        .set_align(FormatAlign::Left)
}

fn note_format() -> Format {
    Format::new()
        .set_font_color(Color::RGB(0x7F7F7F))
        .set_align(FormatAlign::Left)
        .set_text_wrap()
}

fn put(
    sheet: &mut Worksheet,
    row: u32,
    col: u16,
    text: impl Into<String>,
    format: &Format,
) -> Result<(), AppError> {
    sheet
        .write_string_with_format(row, col, text, format)
        .map(|_| ())
        .map_err(xlsx_error)
}

fn merge(
    sheet: &mut Worksheet,
    row: u32,
    first_col: u16,
    last_col: u16,
    text: impl Into<String>,
    format: &Format,
) -> Result<(), AppError> {
    let text = text.into();
    sheet
        .merge_range(row, first_col, row, last_col, &text, format)
        .map(|_| ())
        .map_err(xlsx_error)
}

fn referee_names(model: &Model, referees: &RefereeResult, match_id: usize) -> String {
    let names: Vec<&str> = referees.per_match[match_id]
        .iter()
        .map(|id| model.team_name(*id))
        .collect();
    match names.len() {
        0 => "待定".to_string(),
        1 => format!("{}、待定", names[0]),
        _ => names.join("、"),
    }
}

fn match_points(result: &ScheduleResult, match_id: usize) -> u64 {
    result
        .detail
        .events_for(match_id)
        .map(|event| event.increment)
        .sum()
}

pub fn write_workbook(
    model: &Model,
    result: &ScheduleResult,
    referees: &RefereeResult,
    path: &Path,
) -> Result<(), AppError> {
    let mut workbook = Workbook::new();
    write_schedule_sheet(workbook.add_worksheet(), model, result, referees)?;
    write_detail_sheet(workbook.add_worksheet(), model, result, referees)?;
    write_referee_sheet(workbook.add_worksheet(), model, result, referees)?;
    workbook.save(path).map_err(xlsx_error)?;
    Ok(())
}

fn write_schedule_sheet(
    sheet: &mut Worksheet,
    model: &Model,
    result: &ScheduleResult,
    referees: &RefereeResult,
) -> Result<(), AppError> {
    sheet.set_name("赛程表").map_err(xlsx_error)?;
    let headers = [
        "日期",
        "时段",
        "场地",
        "对阵",
        "义务裁判",
        "大局分",
        "小局分1",
        "小局分2",
        "小局分3",
    ];
    let widths = [16.0, 16.0, 20.0, 34.0, 30.0, 10.0, 10.0, 10.0, 10.0];
    for (index, width) in widths.iter().enumerate() {
        let _ = sheet.set_column_width(index as u16, *width);
    }
    let _ = sheet.set_freeze_panes(3, 0);

    merge(
        sheet,
        0,
        0,
        (headers.len() - 1) as u16,
        format!("{} · 赛程表", model.name),
        &title_format(),
    )?;
    let _ = sheet.set_row_height(0, 30.0);

    let summary = format!(
        "比赛日期：{} 天　|　比赛场次：{} 场　|　方案评分：{} 分（周五跨赛区 n 次记 n^{}，越低越优）",
        model.days.len(),
        model.matches.len(),
        result.detail.total,
        model.options.exponent
    );
    merge(
        sheet,
        1,
        0,
        (headers.len() - 1) as u16,
        summary,
        &note_format(),
    )?;

    let header = header_format();
    for (index, text) in headers.iter().enumerate() {
        put(sheet, 2, index as u16, *text, &header)?;
    }

    let cell = cell_format();
    let left = left_format();
    let day_style = day_format();
    let mut row = 3u32;

    for day in &model.days {
        let mut ids: Vec<usize> = model
            .matches
            .iter()
            .filter(|m| result.assign[m.id].map(|p| p.day) == Some(day.index))
            .map(|m| m.id)
            .collect();
        if ids.is_empty() {
            continue;
        }
        ids.sort_by_key(|id| {
            let placement = result.assign[*id].unwrap();
            (placement.session, placement.venue)
        });

        let day_note = if day.scored {
            format!(
                "{}（{}）· 计分日：跨赛区计出行",
                day.date,
                day.weekday_label()
            )
        } else if day.allow_cross {
            format!("{}（{}）· 允许跨赛区", day.date, day.weekday_label())
        } else {
            format!("{}（{}）", day.date, day.weekday_label())
        };
        merge(
            sheet,
            row,
            0,
            8,
            format!("{}　{} 场", day_note, ids.len()),
            &day_style,
        )?;
        let _ = sheet.set_row_height(row, 22.0);
        row += 1;

        for match_id in ids {
            let placement = result.assign[match_id].unwrap();
            let session = &day.sessions[placement.session];
            let m = &model.matches[match_id];
            put(sheet, row, 0, day.date.clone(), &cell)?;
            put(
                sheet,
                row,
                1,
                format!("{}\n{}-{}", session.name, session.start, session.end),
                &cell,
            )?;
            put(sheet, row, 2, model.venue_name(placement.venue), &cell)?;
            put(
                sheet,
                row,
                3,
                format!("{}  vs  {}", model.team_name(m.a), model.team_name(m.b)),
                &left,
            )?;
            put(
                sheet,
                row,
                4,
                referee_names(model, referees, match_id),
                &left,
            )?;
            for offset in 5..9u16 {
                put(sheet, row, offset, "", &cell)?;
            }
            let _ = sheet.set_row_height(row, 30.0);
            row += 1;
        }
    }

    put(
        sheet,
        row + 1,
        0,
        "说明：大局分与小局分列留空，供比赛现场填写。",
        &note_format(),
    )?;
    Ok(())
}

fn write_detail_sheet(
    sheet: &mut Worksheet,
    model: &Model,
    result: &ScheduleResult,
    referees: &RefereeResult,
) -> Result<(), AppError> {
    sheet.set_name("赛程明细").map_err(xlsx_error)?;
    let headers = [
        "序号",
        "日期",
        "星期",
        "时段",
        "时间",
        "小组",
        "赛区",
        "场地",
        "队伍A",
        "队伍B",
        "义务裁判",
        "评分",
        "大局分",
        "小局分1",
        "小局分2",
        "小局分3",
        "裁判来源",
    ];
    let widths = [
        6.0, 13.0, 8.0, 12.0, 13.0, 12.0, 10.0, 18.0, 20.0, 20.0, 26.0, 10.0, 9.0, 9.0, 9.0, 9.0,
        12.0,
    ];
    for (index, width) in widths.iter().enumerate() {
        let _ = sheet.set_column_width(index as u16, *width);
    }
    let _ = sheet.set_freeze_panes(2, 0);

    merge(
        sheet,
        0,
        0,
        (headers.len() - 1) as u16,
        format!("{} · 赛程明细", model.name),
        &title_format(),
    )?;
    let header = header_format();
    for (index, text) in headers.iter().enumerate() {
        put(sheet, 1, index as u16, *text, &header)?;
    }

    let cell = cell_format();
    let left = left_format();
    let mut ids: Vec<usize> = model
        .matches
        .iter()
        .filter(|m| result.assign[m.id].is_some())
        .map(|m| m.id)
        .collect();
    ids.sort_by_key(|id| {
        let placement = result.assign[*id].unwrap();
        (placement.day, placement.session, placement.venue)
    });

    for (index, match_id) in ids.iter().enumerate() {
        let placement = result.assign[*match_id].unwrap();
        let day = &model.days[placement.day];
        let session = &day.sessions[placement.session];
        let m = &model.matches[*match_id];
        let venue = &model.venues[placement.venue];
        let points = match_points(result, *match_id);

        let row = (index as u32) + 2;
        put(sheet, row, 0, format!("{}", index + 1), &cell)?;
        put(sheet, row, 1, day.date.clone(), &cell)?;
        put(sheet, row, 2, day.weekday_label(), &cell)?;
        put(sheet, row, 3, session.name.clone(), &cell)?;
        put(
            sheet,
            row,
            4,
            format!("{}-{}", session.start, session.end),
            &cell,
        )?;
        put(sheet, row, 5, model.group_name(m.group), &cell)?;
        put(sheet, row, 6, model.zone_name(venue.zone), &cell)?;
        put(sheet, row, 7, venue.name.clone(), &cell)?;
        put(sheet, row, 8, model.team_name(m.a), &left)?;
        put(sheet, row, 9, model.team_name(m.b), &left)?;
        put(
            sheet,
            row,
            10,
            referee_names(model, referees, *match_id),
            &left,
        )?;
        let score_text = if points > 0 {
            format!("{} 分", points)
        } else {
            String::new()
        };
        put(sheet, row, 11, score_text, &cell)?;
        for offset in 12..16u16 {
            put(sheet, row, offset, "", &cell)?;
        }
        put(sheet, row, 16, referees.source[*match_id], &cell)?;
    }
    Ok(())
}

fn write_referee_sheet(
    sheet: &mut Worksheet,
    model: &Model,
    result: &ScheduleResult,
    referees: &RefereeResult,
) -> Result<(), AppError> {
    sheet.set_name("裁判统计").map_err(xlsx_error)?;
    let headers = ["序号", "赛区", "队伍（义务裁判）", "小组", "执裁场次"];
    let widths = [6.0, 12.0, 24.0, 14.0, 11.0];
    for (index, width) in widths.iter().enumerate() {
        let _ = sheet.set_column_width(index as u16, *width);
    }
    let _ = sheet.set_freeze_panes(3, 0);

    merge(
        sheet,
        0,
        0,
        (headers.len() - 1) as u16,
        format!("{} · 义务裁判统计", model.name),
        &title_format(),
    )?;
    let summary = format!(
        "裁判总数：{} 人　|　执裁总人次：{}　|　人均场次：{} - {} 场",
        model.teams.len(),
        referees.total_assignments,
        referees.min_load(),
        referees.max_load()
    );
    merge(
        sheet,
        1,
        0,
        (headers.len() - 1) as u16,
        summary,
        &note_format(),
    )?;

    let header = header_format();
    for (index, text) in headers.iter().enumerate() {
        put(sheet, 2, index as u16, *text, &header)?;
    }

    let cell = cell_format();
    let left = left_format();
    let mut order: Vec<usize> = (0..model.teams.len()).collect();
    order.sort_by(|a, b| {
        model.teams[*a]
            .zone
            .cmp(&model.teams[*b].zone)
            .then_with(|| model.teams[*a].name.cmp(&model.teams[*b].name))
    });

    let mut row = 3u32;
    for (index, team_id) in order.iter().enumerate() {
        let team = &model.teams[*team_id];
        put(sheet, row, 0, format!("{}", index + 1), &cell)?;
        put(sheet, row, 1, model.zone_name(team.zone), &cell)?;
        put(sheet, row, 2, team.name.clone(), &left)?;
        put(sheet, row, 3, model.group_name(team.group), &cell)?;
        put(
            sheet,
            row,
            4,
            format!("{}", referees.loads[*team_id]),
            &cell,
        )?;
        row += 1;
    }

    row += 1;
    merge(
        sheet,
        row,
        0,
        4,
        format!("未安排场次：{} 场", referees.unfilled.len()),
        &day_format(),
    )?;
    row += 1;

    if referees.unfilled.is_empty() {
        merge(
            sheet,
            row,
            0,
            4,
            "全部比赛均已安排 2 名义务裁判。",
            &note_format(),
        )?;
        return Ok(());
    }

    let sub_headers = ["序号", "日期", "时段", "对阵", "缺额 / 原因"];
    for (index, text) in sub_headers.iter().enumerate() {
        put(sheet, row, index as u16, *text, &header)?;
    }
    row += 1;

    for (index, item) in referees.unfilled.iter().enumerate() {
        let m = &model.matches[item.match_id];
        let placement: Option<Placement> = result.assign[item.match_id];
        let (date_text, session_text) = match placement {
            Some(p) => {
                let day = &model.days[p.day];
                let session = &day.sessions[p.session];
                (
                    day.date.clone(),
                    format!("{}\n{}-{}", session.name, session.start, session.end),
                )
            }
            None => (String::new(), String::new()),
        };
        put(sheet, row, 0, format!("{}", index + 1), &cell)?;
        put(sheet, row, 1, date_text, &cell)?;
        put(sheet, row, 2, session_text, &cell)?;
        put(
            sheet,
            row,
            3,
            format!("{}  vs  {}", model.team_name(m.a), model.team_name(m.b)),
            &left,
        )?;
        put(
            sheet,
            row,
            4,
            format!("缺 {} 人：{}", item.missing, item.reason),
            &left,
        )?;
        row += 1;
    }
    Ok(())
}
