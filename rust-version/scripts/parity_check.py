#!/usr/bin/env python3
"""开发期交叉校验：用原 Python 引擎复核 Rust 输出。

用法：
    python3 scripts/parity_check.py examples/sample.json /tmp/sample_out.xlsx

检查三件事：
1. 赛程是否覆盖全部对阵、场地与时段是否冲突、每队每天是否至多一场；
2. 用 engine.score_schedule 复算评分，必须与 Rust 打印的一致；
3. 用 engine._validate_referee_assignments 校验裁判安排是否合法。
"""
from __future__ import annotations

import json
import re
import sys
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2] / "python-version"
sys.path.insert(0, str(ROOT))

import engine  # noqa: E402

NS = {"m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}


def strip_comments(text: str) -> str:
    out, in_string, escaped, index = [], False, False, 0
    while index < len(text):
        char = text[index]
        if in_string:
            out.append(char)
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == '"':
                in_string = False
            index += 1
            continue
        if char == '"':
            in_string = True
            out.append(char)
            index += 1
            continue
        if char == "/" and index + 1 < len(text) and text[index + 1] in "/*":
            if text[index + 1] == "/":
                while index < len(text) and text[index] != "\n":
                    index += 1
            else:
                index += 2
                while index + 1 < len(text) and text[index:index + 2] != "*/":
                    index += 1
                index += 2
            continue
        out.append(char)
        index += 1
    cleaned = "".join(out)
    return re.sub(r",(\s*[}\]])", r"\1", cleaned)


def load_xlsx(path: Path) -> dict[str, list[list[str]]]:
    archive = zipfile.ZipFile(path)
    workbook = ET.fromstring(archive.read("xl/workbook.xml"))
    names = [sheet.get("name") for sheet in workbook.findall(".//m:sheets/m:sheet", NS)]
    shared: list[str] = []
    if "xl/sharedStrings.xml" in archive.namelist():
        root = ET.fromstring(archive.read("xl/sharedStrings.xml"))
        for item in root.findall("m:si", NS):
            shared.append("".join(node.text or "" for node in item.iter(f"{{{NS['m']}}}t")))

    def cell_text(cell) -> str:
        value = cell.find("m:v", NS)
        if value is None:
            return ""
        if cell.get("t") == "s":
            return shared[int(value.text)]
        return value.text or ""

    sheets: dict[str, list[list[str]]] = {}
    for index, name in enumerate(names, 1):
        root = ET.fromstring(archive.read(f"xl/worksheets/sheet{index}.xml"))
        rows = []
        for row in root.findall(".//m:sheetData/m:row", NS):
            cells = {}
            for cell in row.findall("m:c", NS):
                ref = cell.get("r")
                column = re.match(r"([A-Z]+)", ref).group(1)
                cells[column] = cell_text(cell)
            rows.append(cells)
        sheets[name] = rows
    return sheets


def column_values(row: dict[str, str], columns: str) -> list[str]:
    return [row.get(letter, "") for letter in columns]


def build_project(config: dict) -> dict:
    project = {"name": config.get("name", "赛事"), "zones": [], "dates": []}
    team_index = 0
    for zone_index, zone in enumerate(config["zones"]):
        zone_id = f"z{zone_index}"
        teams = []
        venues = []
        for team in (item for group in config["groups"] for item in group["teams"]):
            if team["zone"] != zone["name"]:
                continue
            teams.append({"id": f"t{team_index}", "name": team["name"], "seed": False})
            team_index += 1
        for venue_index, venue in enumerate(zone["venues"]):
            name = venue if isinstance(venue, str) else venue["name"]
            venues.append({"id": f"v{zone_index}-{venue_index}", "name": name})
        project["zones"].append(
            {
                "id": zone_id,
                "name": zone["name"],
                "teams": {"men": teams, "women": []},
                "venues": {"men": venues, "women": []},
            }
        )

    for date_index, date in enumerate(config["dates"]):
        sessions = [
            {
                "id": f"s{date_index}-{session_index}",
                "name": session.get("name") or f"第{session_index + 1}场",
                "start": session["start"],
                "end": session["end"],
            }
            for session_index, session in enumerate(date["sessions"])
        ]
        project["dates"].append({"id": f"d{date_index}", "date": date["date"], "sessions": sessions})
    return project


def build_draw(config: dict, team_ids: dict[str, str]) -> dict:
    groups = []
    for index, group in enumerate(config["groups"]):
        groups.append(
            {
                "id": f"g{index}",
                "name": group["name"],
                "teamIds": [team_ids[team["name"]] for team in group["teams"]],
            }
        )
    return {
        "groups": {
            "men": {"gender": "men", "label": "男子组", "groups": groups},
            "women": {"gender": "women", "label": "女子组", "groups": []},
        }
    }


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    config_path, xlsx_path = Path(sys.argv[1]), Path(sys.argv[2])
    config = json.loads(strip_comments(config_path.read_text(encoding="utf-8")))

    project = build_project(config)
    team_ids = {
        team["name"]: team["id"]
        for zone in project["zones"]
        for team in zone["teams"]["men"]
    }
    draw = build_draw(config, team_ids)
    matches = engine.build_matches(project, draw)
    by_names = {frozenset((m.team_a.name, m.team_b.name)): m for m in matches}

    sessions = engine._sessions(project)
    session_by_key = {(item["date_iso"], item["start"]): item for item in sessions}
    venues = {venue.name: venue for venue in engine._venue_map(project)["men"]}
    teams = engine._team_map(project)

    sheets = load_xlsx(xlsx_path)
    detail = sheets["赛程明细"]
    header = column_values(detail[1], "ABCDEFGHIJKLMNOP")
    index_of = {name: position for position, name in enumerate(header)}
    required = ["日期", "时段", "时间", "场地", "队伍A", "队伍B", "义务裁判"]
    missing = [name for name in required if name not in index_of]
    if missing:
        print(f"FAIL 明细表缺少列：{missing}")
        return 1

    assignment: dict[str, dict] = {}
    referee_assignments: dict[str, list[str]] = {}
    occupied_slots = set()
    team_day = {}

    for row in detail[2:]:
        values = column_values(row, "ABCDEFGHIJKLMNOP")
        if not values[index_of["序号"]]:
            continue
        date_text = values[index_of["日期"]]
        start_text = values[index_of["时间"]].split("-")[0]
        venue_name = values[index_of["场地"]]
        team_a = values[index_of["队伍A"]]
        team_b = values[index_of["队伍B"]]

        match = by_names.get(frozenset((team_a, team_b)))
        if match is None:
            print(f"FAIL 明细里出现引擎不认识的对阵：{team_a} vs {team_b}")
            return 1
        session = session_by_key[(date_text, start_text)]
        venue = venues[venue_name]
        slot_key = (date_text, session["id"], venue.id)
        if slot_key in occupied_slots:
            print(f"FAIL 场地冲突：{slot_key}")
            return 1
        occupied_slots.add(slot_key)

        if venue.zone_id not in match.allowed_zone_ids:
            print(f"FAIL 比赛被排到无权使用的赛区：{team_a} vs {team_b} @ {venue_name}")
            return 1
        if session["is_friday"] and match.team_a.zone_id != match.team_b.zone_id:
            print(f"FAIL 跨区比赛落在计分日：{team_a} vs {team_b}")
            return 1

        for team in (match.team_a, match.team_b):
            key = (team.id, date_text)
            if key in team_day:
                print(f"FAIL {team.name} 在 {date_text} 被安排了多场")
                return 1
            team_day[key] = True

        assignment[match.id] = {
            "index": len(assignment),
            "session": session,
            "date_id": session["date_id"],
            "date_iso": session["date_iso"],
            "date_label": session["date_label"],
            "is_friday": session["is_friday"],
            "venue": venue,
            "session_id": session["id"],
        }

        names = [name for name in values[index_of["义务裁判"]].split("、") if name and name != "待定"]
        ids = []
        for name in names:
            team_id = team_ids.get(name)
            if team_id is None:
                print(f"FAIL 裁判「{name}」不是本项目的队伍")
                return 1
            ids.append(team_id)
        referee_assignments[match.id] = ids

    if len(assignment) != len(matches):
        print(f"FAIL 赛程只覆盖 {len(assignment)} / {len(matches)} 场")
        return 1

    score = engine.score_schedule(project, matches, assignment)
    summary = " ".join(
        cell for row in sheets["赛程表"][:3] for cell in row.values()
    )
    match_score = re.search(r"方案评分：(\d+)", summary)
    if not match_score:
        print("FAIL 赛程表找不到方案评分")
        return 1
    rust_score = int(match_score.group(1))
    if rust_score != score["total"]:
        print(f"FAIL 评分不一致：Rust {rust_score} / engine {score['total']}")
        return 1

    schedule_matches = []
    for match in matches:
        slot = assignment[match.id]
        schedule_matches.append(
            {
                "id": match.id,
                "teamA": {"id": match.team_a.id, "name": match.team_a.name},
                "teamB": {"id": match.team_b.id, "name": match.team_b.name},
                "date": slot["date_iso"],
                "dateLabel": slot["date_label"],
                "sessionId": slot["session"]["id"],
                "start": slot["session"]["start"],
                "end": slot["session"]["end"],
                "zoneId": slot["venue"].zone_id,
                "zoneName": slot["venue"].zone_name,
                "venueName": slot["venue"].name,
            }
        )
    complete = {mid: ids for mid, ids in referee_assignments.items() if len(ids) == 2}
    pending = len(referee_assignments) - len(complete)
    complete_matches = [item for item in schedule_matches if item["id"] in complete]
    try:
        engine._validate_referee_assignments(complete_matches, complete, teams)
    except engine.EngineError as exc:
        print(f"FAIL 裁判安排不合法：{exc.message}")
        return 1

    note = f"，其中 {pending} 场裁判未排满（降级输出）" if pending else ""
    print(
        f"OK {len(matches)} 场全部覆盖，评分 {score['total']} 与 engine 一致，"
        f"周五跨区 {score['fridayCrossCount']} 人次，已排满的裁判校验通过{note}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
