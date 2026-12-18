"""Build the export workbook in the layout of the supplied Excel sample."""
from __future__ import annotations

from collections import Counter, defaultdict
from datetime import date
from typing import Any, Dict, List, Tuple

from xlsx_writer import Workbook, Sheet


TITLE = 1
MEN = 2
WOMEN = 3
ZONE = 4
VENUE = 5
DATE = 6
SESSION = 7
LABEL = 8
BODY = 9
BODY_LEFT = 10
NOTE = 11
VALUE = 12
SUMMARY_LABEL = 13
ALT = 14
TEAM = 15

GENDERS = ("men", "women")
GENDER_LABELS = {"men": "男子组", "women": "女子组"}


def _safe_text(value: Any) -> str:
    if value is None:
        return ""
    return str(value)


def _sorted_dates(project: Dict[str, Any]) -> List[Dict[str, Any]]:
    return sorted(project.get("dates", []), key=lambda item: str(item.get("date", "")))


def _gender_venue_blocks(project: Dict[str, Any], gender: str) -> List[Tuple[Dict[str, Any], List[Dict[str, Any]]]]:
    result: List[Tuple[Dict[str, Any], List[Dict[str, Any]]]] = []
    for zone in project.get("zones", []):
        venues = list(zone.get("venues", {}).get(gender, []))
        if venues:
            result.append((zone, venues))
    return result


def _match_lookup(schedule: Dict[str, Any]) -> Dict[Tuple[str, str, str], Dict[str, Any]]:
    result: Dict[Tuple[str, str, str], Dict[str, Any]] = {}
    for match in schedule.get("matches", []):
        result[(match["dateId"], match["sessionId"], match["venueId"])] = match
    return result


def _referee_lookup(project: Dict[str, Any]) -> Dict[str, List[str]]:
    result: Dict[str, List[str]] = {}
    for assignment in project.get("referees", {}).get("assignments", []):
        result[assignment["matchId"]] = assignment.get("refereeNames", [])
    return result


def _match_title(match: Dict[str, Any]) -> str:
    return f"{match['teamA']['name']}  vs  {match['teamB']['name']}"


def _write_schedule_sheet(project: Dict[str, Any]) -> Sheet:
    schedule = project.get("schedule", {})
    matches = _match_lookup(schedule)
    referees = _referee_lookup(project)
    dates = _sorted_dates(project)
    men_blocks = _gender_venue_blocks(project, "men")
    women_blocks = _gender_venue_blocks(project, "women")
    men_cols = sum(len(venues) * 3 for _, venues in men_blocks)
    women_cols = sum(len(venues) * 3 for _, venues in women_blocks)
    total_cols = 2 + men_cols + women_cols
    sheet = Sheet("赛程表")
    sheet.freeze_panes = "A4"
    sheet.width(1, 12)
    sheet.width(2, 18)
    for col in range(3, total_cols + 1):
        # Each venue uses label / value / score columns.
        position = (col - 3) % 3
        sheet.width(col, 9 if position == 0 else 15)

    title = f"{project.get('name', '赛事')} · 赛事赛程表"
    sheet.set(1, 1, title, TITLE)
    sheet.merge(1, 1, 1, max(2, total_cols), TITLE)
    sheet.height(1, 34)
    summary = (
        f"比赛日期：{len(dates)} 天　|　比赛场次：{len(schedule.get('matches', []))} 场　|　"
        f"方案评分：{schedule.get('score', 0)} 分（周五跨赛区 n 次记 n⁴，越低越优）　|　"
        f"一天多赛：{'允许' if schedule.get('allowMultiplePerDay') else '不允许'}"
    )
    sheet.set(2, 1, summary, NOTE)
    sheet.merge(2, 1, 2, max(2, total_cols), NOTE)
    sheet.height(2, 22)

    row = 3
    for date_item in dates:
        block_start = row
        date_label = _safe_text(date_item.get("label") or date_item.get("date"))
        # Gender headers
        col = 3
        if men_blocks:
            sheet.set(row, col, "男子组", MEN)
            sheet.merge(row, col, row, col + men_cols - 1, MEN)
            col += men_cols
        if women_blocks:
            sheet.set(row, col, "女子组", WOMEN)
            sheet.merge(row, col, row, col + women_cols - 1, WOMEN)
        sheet.set(row, 1, "", DATE)
        sheet.set(row, 2, "时段", DATE)
        sheet.height(row, 24)
        row += 1

        # Zone headers
        col = 3
        for gender, blocks in (("men", men_blocks), ("women", women_blocks)):
            for zone, venues in blocks:
                width = len(venues) * 3
                sheet.set(row, col, _safe_text(zone.get("name", "赛区")), ZONE)
                sheet.merge(row, col, row, col + width - 1, ZONE)
                col += width
        sheet.set(row, 1, "", DATE)
        sheet.set(row, 2, "", DATE)
        sheet.height(row, 22)
        row += 1

        # Venue headers
        col = 3
        for gender, blocks in (("men", men_blocks), ("women", women_blocks)):
            for zone, venues in blocks:
                for venue in venues:
                    sheet.set(row, col, _safe_text(venue.get("name", "场地")), VENUE)
                    sheet.merge(row, col, row, col + 2, VENUE)
                    col += 3
        sheet.set(row, 1, "", DATE)
        sheet.set(row, 2, "", DATE)
        sheet.height(row, 22)
        row += 1

        session_rows_start = row
        sessions = list(date_item.get("sessions", []))
        for session_index, session in enumerate(sessions):
            session_rows_start = min(session_rows_start, row)
            session_top_row = row
            sheet.set(row, 2, f"{session.get('name', '场次')}\n{session.get('start', '')}-{session.get('end', '')}", SESSION)
            sheet.height(row, 28)
            # Match rows: teams, referees, big score, small score 1-3
            labels = ["对阵", "义务裁判", "大局分", "小局分1", "小局分2", "小局分3"]
            for label_index, label in enumerate(labels):
                current_row = row + label_index
                col = 3
                for gender, blocks in (("men", men_blocks), ("women", women_blocks)):
                    for zone, venues in blocks:
                        for venue in venues:
                            match = matches.get((str(date_item.get("id")), str(session.get("id")), str(venue.get("id"))))
                            sheet.set(current_row, col, label, LABEL)
                            if label_index == 0:
                                if match:
                                    sheet.set(current_row, col + 1, match["teamA"]["name"], TEAM)
                                    sheet.set(current_row, col + 2, match["teamB"]["name"], TEAM)
                                else:
                                    sheet.blank(current_row, col + 1, TEAM)
                                    sheet.blank(current_row, col + 2, TEAM)
                            elif label_index == 1:
                                value = "、".join(referees.get(match["id"], [])) if match else "待定"
                                sheet.set(current_row, col + 1, value, BODY)
                                sheet.merge(current_row, col + 1, current_row, col + 2, BODY)
                            else:
                                sheet.blank(current_row, col + 1, BODY)
                                sheet.blank(current_row, col + 2, BODY)
                            col += 3
                sheet.height(current_row, 22)
            sheet.merge(session_top_row, 2, session_top_row + len(labels) - 1, 2, SESSION)
            row += len(labels)
            if session_index < len(sessions) - 1:
                sheet.set(row, 1, "", NOTE)
                sheet.height(row, 6)
                row += 1

        # Date label spans the whole date block.
        block_end = row - 1
        sheet.set(block_start, 1, date_label, DATE)
        sheet.merge(block_start, 1, block_end, 1, DATE)
        sheet.set(block_start, 2, "", DATE)
        sheet.merge(block_start, 2, block_start + 2, 2, DATE)
        row += 1

    sheet.set(row + 1, 1, "说明：大局分与小局分列留空，供比赛现场填写。", NOTE)
    sheet.merge(row + 1, 1, row + 1, max(2, total_cols), NOTE)
    return sheet


def _write_detail_sheet(project: Dict[str, Any]) -> Sheet:
    sheet = Sheet("赛程明细")
    sheet.freeze_panes = "A3"
    headers = ["序号", "日期", "时段", "时间", "性别", "组别", "赛区", "场地", "队伍A", "队伍B", "义务裁判", "大局分", "小局分1", "小局分2", "小局分3"]
    widths = [8, 14, 12, 15, 10, 16, 14, 16, 22, 22, 26, 10, 10, 10, 10]
    for index, width in enumerate(widths, 1):
        sheet.width(index, width)
    sheet.set(1, 1, f"{project.get('name', '赛事')} · 赛程明细", TITLE)
    sheet.merge(1, 1, 1, len(headers), TITLE)
    sheet.height(1, 32)
    for index, header in enumerate(headers, 1):
        sheet.set(2, index, header, ZONE)
    sheet.height(2, 24)
    referees = _referee_lookup(project)
    matches = sorted(
        project.get("schedule", {}).get("matches", []),
        key=lambda item: (item["date"], item["start"], item["gender"], item["zoneName"], item["venueName"]),
    )
    for row_index, match in enumerate(matches, 3):
        values = [
            row_index - 2,
            match["dateLabel"],
            match["sessionName"],
            f"{match['start']}-{match['end']}",
            match["genderLabel"],
            match["groupName"],
            match["zoneName"],
            match["venueName"],
            match["teamA"]["name"],
            match["teamB"]["name"],
            "、".join(referees.get(match["id"], [])) or "待定",
            "",
            "",
            "",
            "",
        ]
        for col, value in enumerate(values, 1):
            style = BODY_LEFT if col in (9, 10, 11) else BODY
            sheet.set(row_index, col, value, style)
    return sheet


def _write_draw_sheet(project: Dict[str, Any]) -> Sheet:
    sheet = Sheet("抽签结果")
    sheet.freeze_panes = "A3"
    headers = ["序号", "性别", "小组", "队伍", "赛区", "种子权"]
    widths = [8, 12, 16, 26, 16, 12]
    for index, width in enumerate(widths, 1):
        sheet.width(index, width)
    sheet.set(1, 1, f"{project.get('name', '赛事')} · 抽签结果", TITLE)
    sheet.merge(1, 1, 1, len(headers), TITLE)
    sheet.height(1, 32)
    for index, header in enumerate(headers, 1):
        sheet.set(2, index, header, ZONE)
    sheet.height(2, 24)
    teams: Dict[str, Dict[str, Any]] = {}
    for zone in project.get("zones", []):
        for gender in GENDERS:
            for team in zone.get("teams", {}).get(gender, []):
                teams[team["id"]] = {**team, "zoneName": zone.get("name", "")}
    row = 3
    for gender in GENDERS:
        gender_draw = project.get("draw", {}).get("groups", {}).get(gender, {})
        for group in gender_draw.get("groups", []):
            for team_id in group.get("teamIds", []):
                team = teams.get(team_id, {})
                values = [row - 2, GENDER_LABELS[gender], group.get("name", ""), team.get("name", ""), team.get("zoneName", ""), "有" if team.get("seed") else "无"]
                for col, value in enumerate(values, 1):
                    sheet.set(row, col, value, BODY_LEFT if col == 4 else BODY)
                row += 1
    return sheet


def _write_referee_sheet(project: Dict[str, Any]) -> Sheet:
    sheet = Sheet("义务裁判统计")
    sheet.freeze_panes = "A3"
    headers = ["序号", "赛区", "性别", "队伍（义务裁判）", "执裁场次"]
    widths = [8, 16, 12, 28, 14]
    for index, width in enumerate(widths, 1):
        sheet.width(index, width)
    sheet.set(1, 1, f"{project.get('name', '赛事')} · 义务裁判统计", TITLE)
    sheet.merge(1, 1, 1, len(headers), TITLE)
    sheet.height(1, 32)
    fairness = project.get("referees", {}).get("fairness", {})
    summary = (
        f"裁判总数：{fairness.get('refereeCount', 0)} 人　|　执裁总人次：{fairness.get('totalAssignments', 0)}　|　"
        f"人均场次：{fairness.get('min', 0)}-{fairness.get('max', 0)} 场"
    )
    sheet.set(2, 1, summary, NOTE)
    sheet.merge(2, 1, 2, len(headers), NOTE)
    sheet.height(2, 22)
    for index, header in enumerate(headers, 1):
        sheet.set(3, index, header, ZONE)
    sheet.height(3, 24)
    loads = project.get("referees", {}).get("loads", [])
    for row_index, load in enumerate(loads, 4):
        values = [row_index - 3, load.get("zoneName", ""), load.get("genderLabel", ""), load.get("teamName", ""), load.get("count", 0)]
        for col, value in enumerate(values, 1):
            sheet.set(row_index, col, value, BODY_LEFT if col == 4 else BODY)
    return sheet


def _write_score_sheet(project: Dict[str, Any]) -> Sheet:
    """评分来源：逐条列出产生分数的“周五跨赛区”比赛，便于核对。"""
    schedule = project.get("schedule", {})
    details = schedule.get("scoreDetails", {}) or {}
    events = details.get("events", []) or []
    teams = details.get("teams", []) or []
    friday_dates = details.get("fridayDates", []) or []

    headers = ["序号", "队伍", "所属赛区", "日期（周五）", "时段", "时间", "对手", "比赛场地", "场地赛区", "该队第 n 次", "累计分数", "本次增量"]
    widths = [8, 22, 14, 16, 14, 15, 22, 18, 14, 12, 12, 12]
    sheet = Sheet("评分来源")
    sheet.freeze_panes = "A4"
    for index, width in enumerate(widths, 1):
        sheet.width(index, width)
    sheet.set(1, 1, f"{project.get('name', '赛事')} · 评分来源（周五跨赛区）", TITLE)
    sheet.merge(1, 1, 1, len(headers), TITLE)
    sheet.height(1, 32)
    summary = (
        f"方案总分：{schedule.get('score', 0)} 分（越低越优）　|　"
        f"周五跨赛区合计：{details.get('fridayCrossCount', 0)} 次　|　"
        f"评分口径：某队在周五到本队赛区之外的场地比赛记 1 次，累计 n 次记 n×n×n×n 分"
    )
    sheet.set(2, 1, summary, NOTE)
    sheet.merge(2, 1, 2, len(headers), NOTE)
    sheet.height(2, 22)
    for index, header in enumerate(headers, 1):
        sheet.set(3, index, header, ZONE)
    sheet.height(3, 24)

    row = 4
    if events:
        for index, event in enumerate(events, 1):
            values = [
                index,
                event.get("teamName", ""),
                event.get("zoneName", ""),
                event.get("dateLabel", ""),
                event.get("sessionName", ""),
                f"{event.get('start', '')}-{event.get('end', '')}" if event.get("start") else "",
                event.get("opponentName", ""),
                event.get("venueName", ""),
                event.get("venueZoneName", ""),
                event.get("nth", 0),
                event.get("cumulativePoints", event.get("points", 0)),
                event.get("increment", 0),
            ]
            for col, value in enumerate(values, 1):
                style = BODY_LEFT if col in (2, 7, 8) else BODY
                sheet.set(row, col, value, style)
            row += 1
    else:
        friday_text = "、".join(item.get("label", "") for item in friday_dates) or "无"
        sheet.set(row, 1, f"本次方案没有任何“周五跨赛区”比赛，评分为 0 分（最理想）。项目中的周五日期：{friday_text}", NOTE)
        sheet.merge(row, 1, row, len(headers), NOTE)
        sheet.height(row, 24)
        row += 1

    row += 1
    sheet.set(row, 1, "队伍小计", ZONE)
    sheet.merge(row, 1, row, 4, ZONE)
    row += 1
    subtotal_headers = ["序号", "队伍", "所属赛区", "周五跨赛区次数", "得分（n×n×n×n）"]
    for index, header in enumerate(subtotal_headers, 1):
        sheet.set(row, index, header, ZONE)
    row += 1
    if teams:
        for index, team in enumerate(teams, 1):
            values = [index, team.get("teamName", ""), team.get("zoneName", ""), team.get("fridayCrossCount", 0), team.get("points", 0)]
            for col, value in enumerate(values, 1):
                sheet.set(row, col, value, BODY_LEFT if col == 2 else BODY)
            row += 1
    else:
        sheet.set(row, 1, "全部队伍的周五跨赛区次数均为 0", NOTE)
        sheet.merge(row, 1, row, 5, NOTE)
        row += 1
    return sheet


def export_workbook(project: Dict[str, Any]) -> bytes:
    workbook = Workbook()
    workbook.sheets.append(_write_schedule_sheet(project))
    workbook.sheets.append(_write_detail_sheet(project))
    workbook.sheets.append(_write_score_sheet(project))
    workbook.sheets.append(_write_draw_sheet(project))
    workbook.sheets.append(_write_referee_sheet(project))
    return workbook.to_bytes()
