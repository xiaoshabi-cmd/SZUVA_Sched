from __future__ import annotations

from collections import defaultdict
from pathlib import Path
import io
import sys
import unittest
import zipfile
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from engine import (  # noqa: E402
    EngineError,
    REFEREE_RULE_VERSION,
    MatchDef,
    TeamRef,
    VenueRef,
    _referee_eligibility,
    _team_map,
    assign_referees,
    create_draw,
    schedule_matches,
    schedule_with_referees,
    score_schedule,
    summarize,
    validate_export_ready,
)
from exporter import export_workbook  # noqa: E402


def make_project() -> dict:
    project = {
        "name": "测试联赛",
        "createdAt": "2026-10-18T00:00:00",
        "zones": [],
        "dates": [],
        "draw": None,
        "schedule": None,
        "referees": None,
    }
    for day in range(5):
        project["dates"].append(
            {
                "id": f"d{day + 1}",
                "label": f"10月{20 + day}日",
                "date": f"2026-10-{20 + day:02d}",
                "sessions": [
                    {"id": f"s{day + 1}a", "name": "第一场", "start": "19:00", "end": "20:30"},
                    {"id": f"s{day + 1}b", "name": "第二场", "start": "20:30", "end": "22:00"},
                ],
            }
        )
    for zone_index in range(2):
        zone = {
            "id": f"z{zone_index + 1}",
            "name": f"赛区{zone_index + 1}",
            "teams": {"men": [], "women": []},
            "venues": {
                "men": [
                    {"id": f"vm{zone_index + 1}-1", "name": "男子场地1"},
                    {"id": f"vm{zone_index + 1}-2", "name": "男子场地2"},
                ],
                "women": [
                    {"id": f"vw{zone_index + 1}-1", "name": "女子场地1"},
                    {"id": f"vw{zone_index + 1}-2", "name": "女子场地2"},
                ],
            },
        }
        for gender in ("men", "women"):
            for team_index in range(3):
                zone["teams"][gender].append(
                    {
                        "id": f"{gender}-{zone_index + 1}-{team_index + 1}",
                        "name": f"{gender}-{zone_index + 1}-{team_index + 1}",
                        "seed": team_index == 0,
                    }
                )
        project["zones"].append(zone)
    return project


def make_slot(date_iso: str, venue_zone: str, index: int = 0, session_id: str = "s1"):
    """构造一个评分用的时段对象。"""
    from datetime import date as date_class

    parsed = date_class.fromisoformat(date_iso)
    session = {
        "id": session_id,
        "name": "第一场",
        "start": "19:00",
        "end": "20:30",
        "start_min": 19 * 60,
        "end_min": 20 * 60 + 30,
        "date": parsed,
        "date_iso": date_iso,
        "date_id": f"d-{date_iso}",
        "date_label": date_iso,
        "weekday": parsed.weekday(),
        "weekday_label": "周五" if parsed.weekday() == 4 else "",
        "is_friday": parsed.weekday() == 4,
    }
    venue = VenueRef(
        id=f"v-{venue_zone}",
        name=f"{venue_zone} 场地",
        zone_id=venue_zone,
        zone_name=f"赛区{venue_zone[-1]}",
        gender="men",
    )
    return {
        "index": index,
        "id": f"{session_id}__{venue.id}",
        "session_id": session_id,
        "date_id": session["date_id"],
        "date": parsed,
        "date_iso": date_iso,
        "date_label": date_iso,
        "weekday": parsed.weekday(),
        "weekday_label": session["weekday_label"],
        "is_friday": session["is_friday"],
        "session": session,
        "venue": venue,
        "gender": "men",
    }


def make_referee_friendly_schedule(project: dict):
    draw = create_draw(project, random_seed=1)
    schedule = schedule_matches(project, draw, False, 20, 1)
    matches = []
    used = set()
    for match in schedule["matches"]:
        key = (match["date"], match["start"], match["end"], match["zoneId"])
        if key in used:
            continue
        used.add(key)
        matches.append(match)
    schedule["matches"] = matches
    return draw, schedule


class EngineTests(unittest.TestCase):
    def setUp(self):
        self.project = make_project()

    def test_draw_balances_teams_seeds_and_zones(self):
        draw = create_draw(self.project, random_seed=7)
        for gender in ("men", "women"):
            groups = draw["groups"][gender]["groups"]
            self.assertEqual(len(groups), 2)
            sizes = [len(group["teamIds"]) for group in groups]
            self.assertLessEqual(max(sizes) - min(sizes), 1)
            seeded = [group["seedCount"] for group in groups]
            self.assertLessEqual(max(seeded) - min(seeded), 1)
            ids = [team_id for group in groups for team_id in group["teamIds"]]
            self.assertEqual(len(ids), 6)
            self.assertEqual(len(set(ids)), 6)

    def test_schedule_hard_constraints_and_candidate_scoring(self):
        draw = create_draw(self.project, random_seed=7)
        schedule = schedule_matches(
            self.project,
            draw,
            allow_multiple_per_day=False,
            desired_candidates=10,
            random_seed=7,
        )
        self.assertEqual(len(schedule["matches"]), 12)
        self.assertGreaterEqual(schedule["candidatesGenerated"], 1)
        self.assertEqual(schedule["candidateScores"][0], schedule["score"])
        self.assertEqual(schedule["scoreDirection"], "asc")

        team_session = set()
        team_date_zone = {}
        team_date_count = defaultdict(int)
        for match in schedule["matches"]:
            self.assertIn(match["zoneId"], {match["teamA"]["zoneId"], match["teamB"]["zoneId"]})
            for team in (match["teamA"], match["teamB"]):
                session_key = (team["id"], match["sessionId"])
                self.assertNotIn(session_key, team_session)
                team_session.add(session_key)
                date_key = (team["id"], match["dateId"])
                previous_zone = team_date_zone.get(date_key)
                if previous_zone:
                    self.assertEqual(previous_zone, match["zoneId"])
                team_date_zone[date_key] = match["zoneId"]
                team_date_count[date_key] += 1
                self.assertLessEqual(team_date_count[date_key], 1)

    def test_generates_fifty_candidate_schedules_when_capacity_allows(self):
        draw = create_draw(self.project, random_seed=17)
        schedule = schedule_matches(
            self.project,
            draw,
            allow_multiple_per_day=False,
            desired_candidates=50,
            random_seed=17,
        )
        self.assertEqual(len(schedule["candidateScores"]), 50)
        self.assertGreaterEqual(schedule["candidatesGenerated"], 50)
        self.assertEqual(schedule["candidateScores"], sorted(schedule["candidateScores"]))
        self.assertEqual(schedule["bestScore"], schedule["candidateScores"][0])

    def test_schedule_with_referees_selects_lowest_feasible_candidate(self):
        draw = create_draw(self.project, random_seed=7)
        combined = schedule_with_referees(
            self.project,
            draw,
            allow_multiple_per_day=False,
            desired_candidates=50,
            random_seed=7,
        )
        schedule = combined["schedule"]
        referees = combined["referees"]
        selection = schedule["refereeSelection"]
        self.assertEqual(selection["selectedRank"], selection["candidatesTried"])
        self.assertEqual(selection["failedCandidates"], selection["selectedRank"] - 1)
        self.assertEqual(selection["selectedScore"], schedule["score"])
        self.assertEqual(len(referees["assignments"]), len(schedule["matches"]))
        self.assertEqual(referees["ruleVersion"], REFEREE_RULE_VERSION)
        if schedule["score"] > schedule["candidateScores"][0]:
            self.assertGreater(selection["selectedRank"], 1)

        self.project.update({"draw": draw, "schedule": schedule, "referees": referees})
        validate_export_ready(self.project)

    def test_schedule_with_referees_tries_candidates_in_ascending_score_order(self):
        draw = create_draw(self.project, random_seed=3)
        seen_scores = []

        def fake_assign(project, schedule):
            seen_scores.append(schedule["score"])
            if len(seen_scores) == 1:
                raise EngineError("模拟裁判不可行")
            return {"ruleVersion": REFEREE_RULE_VERSION, "assignments": [], "loads": [], "fairness": {}}

        with patch("engine.assign_referees", side_effect=fake_assign):
            combined = schedule_with_referees(
                self.project,
                draw,
                allow_multiple_per_day=False,
                desired_candidates=5,
                random_seed=3,
            )
        self.assertEqual(seen_scores, sorted(seen_scores))
        self.assertEqual(combined["schedule"]["refereeSelection"]["selectedRank"], 2)

    def test_schedule_with_referees_reports_when_all_candidates_fail(self):
        draw = create_draw(self.project, random_seed=5)
        with patch("engine.assign_referees", side_effect=EngineError("模拟裁判不可行")):
            with self.assertRaises(EngineError) as context:
                schedule_with_referees(
                    self.project,
                    draw,
                    allow_multiple_per_day=False,
                    desired_candidates=3,
                    random_seed=5,
                )
        self.assertIn("按评分由低向高", context.exception.message)
        self.assertGreater(context.exception.details["candidatesTried"], 0)

    def test_friday_cross_zone_scoring_uses_fourth_power(self):
        """周五跨赛区 1 次记 1 分，2 次记 16 分（n×n×n×n）。"""
        home = TeamRef(id="t1", name="本区队", zone_id="z1", zone_name="赛区1", gender="men", seed=False)
        away = TeamRef(id="t2", name="外区队", zone_id="z2", zone_name="赛区2", gender="men", seed=False)
        matches = [
            MatchDef(id="m1", gender="men", group_id="g1", group_name="男子A组", team_a=home, team_b=away),
            MatchDef(id="m2", gender="men", group_id="g1", group_name="男子A组", team_a=home, team_b=away),
        ]
        project = {"dates": [{"id": "d-fri", "date": "2026-10-23"}]}
        friday_slots = {
            "m1": make_slot("2026-10-23", "z1", index=0),
            "m2": make_slot("2026-10-23", "z2", index=1, session_id="s2"),
        }
        result = score_schedule(project, matches, friday_slots)
        self.assertEqual(result["fridayCrossCount"], 2)
        self.assertEqual(result["total"], 2)
        self.assertEqual(result["teamScores"]["t1"], 1)
        self.assertEqual(result["teamScores"]["t2"], 1)

        # 同一个队伍两次都在外赛区作赛，累计 2 次 → 16 分
        same_team_slots = {
            "m1": make_slot("2026-10-23", "z1", index=0),
            "m2": make_slot("2026-10-23", "z1", index=1, session_id="s2"),
        }
        result = score_schedule(project, matches, same_team_slots)
        self.assertEqual(result["teamScores"]["t2"], 16)
        self.assertEqual(result["total"], 16)
        events = result["events"]
        self.assertEqual([event["nth"] for event in events], [1, 2])
        self.assertEqual([event["cumulativePoints"] for event in events], [1, 16])
        self.assertEqual(events[0]["opponentName"], "本区队")
        self.assertEqual(events[0]["venueZoneName"], "赛区1")
        self.assertEqual(result["fridayDates"][0]["date"], "2026-10-23")

    def test_non_friday_and_home_matches_score_zero(self):
        home = TeamRef(id="t1", name="本区甲队", zone_id="z1", zone_name="赛区1", gender="men", seed=False)
        peer = TeamRef(id="t2", name="本区乙队", zone_id="z1", zone_name="赛区1", gender="men", seed=False)
        away = TeamRef(id="t3", name="外区队", zone_id="z2", zone_name="赛区2", gender="men", seed=False)
        local_match = MatchDef(id="m1", gender="men", group_id="g1", group_name="男子A组", team_a=home, team_b=peer)
        cross_match = MatchDef(id="m2", gender="men", group_id="g1", group_name="男子A组", team_a=home, team_b=away)
        project = {"dates": [{"id": "d-fri", "date": "2026-10-23"}, {"id": "d-sat", "date": "2026-10-24"}]}
        # 同赛区比赛不存在跨赛区出行，任何日期都不计分
        self.assertEqual(score_schedule(project, [local_match], {"m1": make_slot("2026-10-23", "z1")})["total"], 0)
        # 周六跨赛区不计分
        self.assertEqual(score_schedule(project, [cross_match], {"m2": make_slot("2026-10-24", "z1")})["total"], 0)
        # 周五跨赛区计 1 分
        self.assertEqual(score_schedule(project, [cross_match], {"m2": make_slot("2026-10-23", "z1")})["total"], 1)

    def test_schedule_keeps_cross_zone_matches_off_fridays(self):
        draw = create_draw(self.project, random_seed=7)
        schedule = schedule_matches(self.project, draw, False, 20, 7)
        self.assertEqual(schedule["score"], 0)
        self.assertEqual(schedule["scoreDetails"]["fridayCrossCount"], 0)
        for match in schedule["matches"]:
            if match["teamA"]["zoneId"] == match["teamB"]["zoneId"]:
                continue
            self.assertFalse(match["isFriday"], "跨赛区比赛应尽量避开周五")

    def test_second_pass_optimization_reports_and_never_worsens(self):
        draw = create_draw(self.project, random_seed=11)
        schedule = schedule_matches(self.project, draw, False, 30, 11)
        optimization = schedule["optimization"]
        self.assertIn("ilsRounds", optimization)
        self.assertIn("ilsAccepted", optimization)
        self.assertLessEqual(optimization["scoreAfter"], optimization["scoreBefore"])
        self.assertEqual(optimization["scoreAfter"], schedule["score"])
        self.assertEqual(schedule["bestScore"], schedule["score"])

    def test_referees_two_per_match_and_balanced(self):
        draw, schedule = make_referee_friendly_schedule(self.project)
        referees = assign_referees(self.project, schedule)
        self.assertEqual(referees["ruleVersion"], REFEREE_RULE_VERSION)
        self.assertEqual(len(referees["assignments"]), len(schedule["matches"]))
        home_zone = {
            team["id"]: zone["id"]
            for zone in self.project["zones"]
            for gender in ("men", "women")
            for team in zone["teams"][gender]
        }
        occupied_slots = set()
        referee_day_zones = {}
        for assignment in referees["assignments"]:
            self.assertEqual(len(assignment["refereeTeamIds"]), 2)
            self.assertEqual(len(set(assignment["refereeTeamIds"])), 2)
            self.assertNotIn(assignment["teamA"], assignment["refereeNames"])
            self.assertNotIn(assignment["teamB"], assignment["refereeNames"])
            for referee_id, referee_name in zip(assignment["refereeTeamIds"], assignment["refereeNames"]):
                self.assertTrue(referee_name.endswith("（男）") or referee_name.endswith("（女）"))
                slot_key = (referee_id, assignment["date"], assignment["start"], assignment["end"])
                self.assertNotIn(slot_key, occupied_slots)
                occupied_slots.add(slot_key)
                day_key = (referee_id, assignment["date"])
                previous_zone = referee_day_zones.get(day_key)
                if previous_zone:
                    self.assertEqual(previous_zone, assignment["zoneId"])
                referee_day_zones[day_key] = assignment["zoneId"]
                day_matches = [
                    item for item in schedule["matches"]
                    if item["date"] == assignment["date"]
                    and referee_id in (item["teamA"]["id"], item["teamB"]["id"])
                ]
                if day_matches:
                    self.assertTrue(all(item["zoneId"] == assignment["zoneId"] for item in day_matches))
                else:
                    self.assertEqual(assignment["zoneId"], home_zone[referee_id])
        for load in referees["loads"]:
            self.assertTrue(load["teamName"].endswith("（男）") or load["teamName"].endswith("（女）"))
        fairness = referees["fairness"]
        self.assertLessEqual(fairness["max"] - fairness["min"], 1)

    def test_referee_cannot_officiate_two_matches_in_same_time_period(self):
        teams = [
            {"id": f"m{index}", "name": f"男队{index}", "seed": False}
            for index in range(1, 7)
        ]
        project = {
            "zones": [
                {
                    "id": "z1",
                    "name": "赛区1",
                    "teams": {"men": teams, "women": []},
                    "venues": {"men": [], "women": []},
                }
            ],
            "dates": [],
        }

        def match(match_id, team_a, team_b):
            return {
                "id": match_id,
                "teamA": team_a,
                "teamB": team_b,
                "date": "2026-10-20",
                "dateLabel": "10月20日",
                "start": "19:00",
                "end": "20:30",
                "sessionId": "s1",
                "zoneId": "z1",
                "zoneName": "赛区1",
                "venueName": "男子场地1",
            }

        schedule = {
            "matches": [
                match("match1", teams[0], teams[1]),
                match("match2", teams[2], teams[3]),
            ]
        }
        with self.assertRaises(EngineError) as context:
            assign_referees(project, schedule)
        self.assertIn("无法满足", context.exception.message)

    def test_referee_without_same_day_cross_zone_match_stays_in_home_zone(self):
        project = {
            "zones": [
                {
                    "id": "z1",
                    "name": "赛区1",
                    "teams": {"men": [{"id": "home", "name": "本区队", "seed": False}], "women": []},
                    "venues": {"men": [], "women": []},
                },
                {
                    "id": "z2",
                    "name": "赛区2",
                    "teams": {
                        "men": [
                            {"id": "away-a", "name": "外区A", "seed": False},
                            {"id": "away-b", "name": "外区B", "seed": False},
                        ],
                        "women": [],
                    },
                    "venues": {"men": [], "women": []},
                },
            ]
        }
        teams = _team_map(project)
        target = {
            "id": "target",
            "teamA": {"id": "away-a", "name": "外区A"},
            "teamB": {"id": "away-b", "name": "外区B"},
            "date": "2026-10-20",
            "start": "19:00",
            "end": "20:30",
            "sessionId": "s1",
            "zoneId": "z2",
        }
        other_day_cross_zone_match = {
            "id": "cross",
            "teamA": {"id": "home", "name": "本区队"},
            "teamB": {"id": "away-a", "name": "外区A"},
            "date": "2026-10-21",
            "start": "19:00",
            "end": "20:30",
            "sessionId": "s2",
            "zoneId": "z2",
        }
        team_schedule = {
            "home": [other_day_cross_zone_match],
            "away-a": [other_day_cross_zone_match],
        }
        self.assertFalse(_referee_eligibility(target, teams["home"], {}))
        self.assertFalse(_referee_eligibility(target, teams["home"], team_schedule))

        same_day_away_match = {
            **other_day_cross_zone_match,
            "date": "2026-10-20",
            "sessionId": "s1",
        }
        same_day_schedule = {"home": [same_day_away_match]}
        away_target = {
            **target,
            "sessionId": "s2",
            "start": "20:30",
            "end": "22:00",
        }
        self.assertTrue(_referee_eligibility(away_target, teams["home"], same_day_schedule))

        home_target = {
            **target,
            "zoneId": "z1",
        }
        self.assertFalse(_referee_eligibility(home_target, teams["home"], same_day_schedule))

    def test_export_rejects_stale_referee_rule_version(self):
        draw, schedule = make_referee_friendly_schedule(self.project)
        referees = assign_referees(self.project, schedule)
        self.project.update({"draw": draw, "schedule": schedule, "referees": referees})
        validate_export_ready(self.project)

        referees["ruleVersion"] = REFEREE_RULE_VERSION - 1
        with self.assertRaises(EngineError) as context:
            validate_export_ready(self.project)
        self.assertIn("规则已更新", context.exception.message)

    def test_export_rejects_off_day_referee_in_other_zone(self):
        match = {
            "id": "m1",
            "teamA": {"id": "away1", "name": "外区1"},
            "teamB": {"id": "away2", "name": "外区2"},
            "date": "2026-10-20",
            "dateLabel": "10月20日",
            "start": "19:00",
            "end": "20:30",
            "sessionId": "s1",
            "zoneId": "z2",
            "zoneName": "赛区2",
            "venueName": "男子场地1",
        }
        project = {
            "name": "规则校验",
            "zones": [
                {
                    "id": "z1",
                    "name": "赛区1",
                    "teams": {"men": [{"id": "home1", "name": "本区1", "seed": False}], "women": []},
                    "venues": {"men": [], "women": []},
                },
                {
                    "id": "z2",
                    "name": "赛区2",
                    "teams": {
                        "men": [
                            {"id": "away1", "name": "外区1", "seed": False},
                            {"id": "away2", "name": "外区2", "seed": False},
                            {"id": "away3", "name": "外区3", "seed": False},
                        ],
                        "women": [],
                    },
                    "venues": {"men": [], "women": []},
                },
            ],
            "dates": [],
            "draw": {"createdAt": "2026-10-18T00:00:00"},
            "schedule": {"matches": [match]},
            "referees": {
                "ruleVersion": REFEREE_RULE_VERSION,
                "assignments": [
                    {
                        "matchId": "m1",
                        "refereeTeamIds": ["home1", "away3"],
                        "refereeNames": ["本区1（男）", "外区3（男）"],
                    }
                ],
                "loads": [],
            },
        }
        with self.assertRaises(EngineError) as context:
            validate_export_ready(project)
        self.assertIn("当天没有本队比赛", context.exception.message)
        self.assertIn("本队赛区之外", context.exception.message)

    def test_export_is_valid_xlsx_package(self):
        draw, schedule = make_referee_friendly_schedule(self.project)
        referees = assign_referees(self.project, schedule)
        self.project.update({"draw": draw, "schedule": schedule, "referees": referees})
        content = export_workbook(self.project)
        self.assertTrue(content.startswith(b"PK"))
        with zipfile.ZipFile(io.BytesIO(content)) as archive:
            names = set(archive.namelist())
            self.assertIn("xl/workbook.xml", names)
            self.assertIn("xl/styles.xml", names)
            self.assertIn("xl/worksheets/sheet1.xml", names)
            workbook_xml = archive.read("xl/workbook.xml").decode("utf-8")
            self.assertIn("赛程表", workbook_xml)
            self.assertIn("义务裁判统计", workbook_xml)
            self.assertIn("评分来源", workbook_xml)

        try:
            from openpyxl import load_workbook
        except ImportError:
            return
        workbook = load_workbook(io.BytesIO(content))
        sheet = workbook["赛程表"]
        ranges = list(sheet.merged_cells.ranges)
        overlaps = 0
        for index, left in enumerate(ranges):
            for right in ranges[index + 1:]:
                if (
                    left.min_row <= right.max_row
                    and right.min_row <= left.max_row
                    and left.min_col <= right.max_col
                    and right.min_col <= left.max_col
                ):
                    overlaps += 1
        self.assertEqual(overlaps, 0)
        self.assertIn("测试联赛", sheet["A1"].value)

        session_time_merges = [
            item for item in ranges
            if item.min_col == 2 and item.max_col == 2 and item.max_row - item.min_row == 5
        ]
        self.assertGreaterEqual(len(session_time_merges), 1)

        def is_horizontally_merged(cell):
            return any(
                item.min_row <= cell.row <= item.max_row
                and item.min_col <= cell.column <= item.max_col
                and item.max_col > item.min_col
                for item in ranges
            )

        first_match = schedule["matches"][0]
        for team_name in (first_match["teamA"]["name"], first_match["teamB"]["name"]):
            cells = [
                cell
                for row in sheet.iter_rows()
                for cell in row
                if cell.value == team_name
            ]
            self.assertGreaterEqual(len(cells), 1)
            self.assertFalse(is_horizontally_merged(cells[0]))

        detail_headers = [cell.value for cell in workbook["赛程明细"][2]]
        self.assertIn("队伍A", detail_headers)
        self.assertIn("队伍B", detail_headers)
        self.assertIn("小局分1", detail_headers)

    def test_summary_counts(self):
        summary = summarize(self.project)
        self.assertEqual(summary["zones"], 2)
        self.assertEqual(summary["dates"], 5)
        self.assertEqual(summary["menTeams"], 6)
        self.assertEqual(summary["womenTeams"], 6)


if __name__ == "__main__":
    unittest.main()
