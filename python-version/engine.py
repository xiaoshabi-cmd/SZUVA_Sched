"""Core algorithms for the tournament draw and scheduler.

The module intentionally uses only the Python standard library so the app can
run on a fresh Windows machine without installing packages.
"""
from __future__ import annotations

from collections import Counter, defaultdict
from dataclasses import dataclass
from datetime import date, datetime
from typing import Any, Dict, List, Optional, Sequence, Tuple
import random
import secrets
import time


GENDERS: Tuple[str, ...] = ("men", "women")
GENDER_LABELS = {"men": "男子组", "women": "女子组"}
REFEREE_GENDER_MARKS = {"men": "男", "women": "女"}
WEEKDAY_LABELS: Tuple[str, ...] = ("周一", "周二", "周三", "周四", "周五", "周六", "周日")
FRIDAY_WEEKDAY = 4
# 评分口径：某队在周五打一场跨赛区比赛（比赛场地不在本队赛区）记 1 次，
# 累计 n 次记 n * n * n * n 分（n 的 4 次方）。分数越低越优。
CROSS_ZONE_EXPONENT = 4
DEFAULT_CANDIDATE_COUNT = 50
SCHEDULE_TIME_BUDGET = 20.0
REFEREE_RULE_VERSION = 2


class EngineError(Exception):
    """A user-facing scheduling/draw failure."""

    def __init__(self, message: str, details: Optional[Dict[str, Any]] = None):
        super().__init__(message)
        self.message = message
        self.details = details or {}


@dataclass
class TeamRef:
    id: str
    name: str
    zone_id: str
    zone_name: str
    gender: str
    seed: bool


@dataclass
class VenueRef:
    id: str
    name: str
    zone_id: str
    zone_name: str
    gender: str


@dataclass
class MatchDef:
    id: str
    gender: str
    group_id: str
    group_name: str
    team_a: TeamRef
    team_b: TeamRef

    @property
    def team_ids(self) -> Tuple[str, str]:
        return (self.team_a.id, self.team_b.id)

    @property
    def allowed_zone_ids(self) -> List[str]:
        result: List[str] = []
        for zone_id in (self.team_a.zone_id, self.team_b.zone_id):
            if zone_id and zone_id not in result:
                result.append(zone_id)
        return result


def _parse_date(value: str) -> date:
    try:
        return datetime.strptime(str(value), "%Y-%m-%d").date()
    except (TypeError, ValueError) as exc:
        raise EngineError(f"比赛日期格式不正确：{value}") from exc


def _minutes(value: str) -> int:
    try:
        hour, minute = str(value).split(":", 1)
        return int(hour) * 60 + int(minute)
    except (TypeError, ValueError) as exc:
        raise EngineError(f"时间格式不正确：{value}，请使用 HH:MM") from exc


def referee_display_name(team: TeamRef) -> str:
    return f"{team.name}（{REFEREE_GENDER_MARKS.get(team.gender, '')}）"


def _team_map(project: Dict[str, Any]) -> Dict[str, TeamRef]:
    result: Dict[str, TeamRef] = {}
    for zone in project.get("zones", []):
        zone_id = str(zone.get("id", ""))
        zone_name = str(zone.get("name", "未命名赛区"))
        for gender in GENDERS:
            teams = zone.get("teams", {}).get(gender, [])
            for raw in teams:
                team_id = str(raw.get("id", ""))
                if not team_id:
                    continue
                result[team_id] = TeamRef(
                    id=team_id,
                    name=str(raw.get("name", "未命名队伍")).strip() or "未命名队伍",
                    zone_id=zone_id,
                    zone_name=zone_name,
                    gender=gender,
                    seed=bool(raw.get("seed", False)),
                )
    return result


def _venue_map(project: Dict[str, Any]) -> Dict[str, List[VenueRef]]:
    result: Dict[str, List[VenueRef]] = {gender: [] for gender in GENDERS}
    for zone in project.get("zones", []):
        zone_id = str(zone.get("id", ""))
        zone_name = str(zone.get("name", "未命名赛区"))
        for gender in GENDERS:
            for raw in zone.get("venues", {}).get(gender, []):
                venue_id = str(raw.get("id", ""))
                if not venue_id:
                    continue
                result[gender].append(
                    VenueRef(
                        id=venue_id,
                        name=str(raw.get("name", "未命名场地")).strip() or "未命名场地",
                        zone_id=zone_id,
                        zone_name=zone_name,
                        gender=gender,
                    )
                )
    return result


def _sessions(project: Dict[str, Any]) -> List[Dict[str, Any]]:
    result: List[Dict[str, Any]] = []
    for date_index, raw_date in enumerate(project.get("dates", [])):
        parsed = _parse_date(raw_date.get("date"))
        date_id = str(raw_date.get("id", f"date-{date_index + 1}"))
        for session_index, raw_session in enumerate(raw_date.get("sessions", [])):
            start = str(raw_session.get("start", ""))
            end = str(raw_session.get("end", ""))
            start_min = _minutes(start)
            end_min = _minutes(end)
            if end_min <= start_min:
                raise EngineError(
                    f"{raw_date.get('label') or parsed.isoformat()} 的"
                    f"{raw_session.get('name', '时段')}结束时间必须晚于开始时间"
                )
            result.append(
                {
                    "id": str(raw_session.get("id", f"session-{date_index}-{session_index}")),
                    "name": str(raw_session.get("name", "未命名场次")),
                    "start": start,
                    "end": end,
                    "start_min": start_min,
                    "end_min": end_min,
                    "date_id": date_id,
                    "date_label": str(raw_date.get("label") or parsed.isoformat()),
                    "date": parsed,
                    "date_iso": parsed.isoformat(),
                    "weekday": parsed.weekday(),
                    "weekday_label": WEEKDAY_LABELS[parsed.weekday()],
                    "is_friday": parsed.weekday() == FRIDAY_WEEKDAY,
                }
            )
    return result


def _draw_cost(groups: Sequence[List[TeamRef]]) -> float:
    sizes = [len(group) for group in groups]
    size_cost = (max(sizes) - min(sizes)) ** 2 * 10000
    seed_counts = [sum(1 for team in group if team.seed) for group in groups]
    seed_cost = (max(seed_counts) - min(seed_counts)) ** 2 * 5000
    zone_penalty = 0
    zone_counts: Dict[str, List[int]] = defaultdict(lambda: [0 for _ in groups])
    for index, group in enumerate(groups):
        for team in group:
            zone_counts[team.zone_id][index] += 1
    for counts in zone_counts.values():
        zone_penalty += (max(counts) - min(counts)) ** 2 * 180
        zone_penalty += sum(counts) ** 2 * 2
    return size_cost + seed_cost + zone_penalty


def _balanced_groups(teams: List[TeamRef], rng: random.Random, gender_label: str) -> List[Dict[str, Any]]:
    if len(teams) < 2:
        raise EngineError(f"{gender_label}至少需要 2 支队伍才能分成两个小组")

    base_caps = [(len(teams) + 1) // 2, len(teams) // 2]
    best_groups: Optional[List[List[TeamRef]]] = None
    best_cost = float("inf")

    for _ in range(900):
        caps = list(base_caps)
        if rng.random() < 0.5:
            caps.reverse()
        groups: List[List[TeamRef]] = [[], []]
        seeds = [team for team in teams if team.seed]
        others = [team for team in teams if not team.seed]
        rng.shuffle(seeds)
        rng.shuffle(others)

        for team in seeds:
            options = [index for index in (0, 1) if len(groups[index]) < caps[index]]
            if not options:
                options = [0, 1]
            chosen = min(
                options,
                key=lambda index: (
                    sum(1 for item in groups[index] if item.seed),
                    len(groups[index]),
                    sum(1 for item in groups[index] if item.zone_id == team.zone_id),
                    rng.random(),
                ),
            )
            groups[chosen].append(team)

        for team in others:
            options = [index for index in (0, 1) if len(groups[index]) < caps[index]]
            if not options:
                options = [0, 1]
            chosen = min(
                options,
                key=lambda index: (
                    len(groups[index]),
                    sum(1 for item in groups[index] if item.zone_id == team.zone_id),
                    rng.random(),
                ),
            )
            groups[chosen].append(team)

        cost = _draw_cost(groups) + rng.random() * 90
        if cost < best_cost:
            best_cost = cost
            best_groups = [list(group) for group in groups]

    assert best_groups is not None
    result: List[Dict[str, Any]] = []
    for index, group in enumerate(best_groups):
        group.sort(key=lambda team: (not team.seed, team.zone_name, team.name))
        zone_counter: Counter[str] = Counter()
        zone_names: Dict[str, str] = {}
        for team in group:
            zone_counter[team.zone_id] += 1
            zone_names[team.zone_id] = team.zone_name
        result.append(
            {
                "id": f"{gender_label}-{index + 1}",
                "name": f"{gender_label[:2]}{'AB'[index]}组",
                "teamIds": [team.id for team in group],
                "seedCount": sum(1 for team in group if team.seed),
                "zoneBreakdown": [
                    {"zoneId": zone_id, "zoneName": zone_names[zone_id], "count": count}
                    for zone_id, count in sorted(zone_counter.items())
                ],
            }
        )
    return result


def create_draw(project: Dict[str, Any], random_seed: Optional[int] = None) -> Dict[str, Any]:
    """Split each gender into two balanced groups.

    Balance priorities: total teams, seeded teams, then teams from each zone.
    """
    rng = random.Random(random_seed if random_seed is not None else secrets.randbits(64))
    team_map = _team_map(project)
    result: Dict[str, Any] = {}
    for gender in GENDERS:
        teams = [team for team in team_map.values() if team.gender == gender]
        if not teams:
            raise EngineError(f"还没有添加{GENDER_LABELS[gender]}队伍")
        result[gender] = {
            "gender": gender,
            "label": GENDER_LABELS[gender],
            "groups": _balanced_groups(teams, rng, GENDER_LABELS[gender]),
        }
    return {
        "createdAt": datetime.now().isoformat(timespec="seconds"),
        "groups": result,
    }


def build_matches(project: Dict[str, Any], draw: Dict[str, Any]) -> List[MatchDef]:
    teams = _team_map(project)
    matches: List[MatchDef] = []
    for gender in GENDERS:
        gender_draw = draw.get("groups", {}).get(gender, {})
        for group_index, group in enumerate(gender_draw.get("groups", [])):
            group_teams = [teams[team_id] for team_id in group.get("teamIds", []) if team_id in teams]
            for left_index in range(len(group_teams)):
                for right_index in range(left_index + 1, len(group_teams)):
                    team_a = group_teams[left_index]
                    team_b = group_teams[right_index]
                    matches.append(
                        MatchDef(
                            id=f"{gender}-{group_index + 1}-{left_index + 1}-{right_index + 1}",
                            gender=gender,
                            group_id=str(group.get("id", f"{gender}-{group_index + 1}")),
                            group_name=str(group.get("name", f"{GENDER_LABELS[gender]}小组")),
                            team_a=team_a,
                            team_b=team_b,
                        )
                    )
    if not matches:
        raise EngineError("抽签结果中没有可生成的比赛")
    return matches


def _setup_validation(project: Dict[str, Any]) -> Tuple[List[Dict[str, Any]], Dict[str, List[VenueRef]]]:
    dates = project.get("dates", [])
    if not dates:
        raise EngineError("请至少添加一个比赛日期")
    sessions = _sessions(project)
    if not sessions:
        raise EngineError("请至少为比赛日期添加一个时段")
    seen_slots: set[Tuple[str, int, int]] = set()
    for session in sessions:
        key = (session["date_iso"], session["start_min"], session["end_min"])
        if key in seen_slots:
            raise EngineError(f"{session['date_label']} 存在重复时段：{session['start']}-{session['end']}")
        seen_slots.add(key)

    venues = _venue_map(project)
    zones = project.get("zones", [])
    if not zones:
        raise EngineError("请至少创建一个赛区")
    for zone in zones:
        zone_name = str(zone.get("name", "未命名赛区"))
        zone_id = str(zone.get("id", ""))
        for gender in GENDERS:
            teams = zone.get("teams", {}).get(gender, [])
            venues_for_gender = [venue for venue in venues[gender] if venue.zone_id == zone_id]
            if teams and not venues_for_gender:
                raise EngineError(
                    f"{zone_name}已添加{GENDER_LABELS[gender]}队伍，但没有{GENDER_LABELS[gender]}场地"
                )
    return sessions, venues


def _sessions_overlap(left: Dict[str, Any], right: Dict[str, Any]) -> bool:
    return left["start_min"] < right["end_min"] and right["start_min"] < left["end_min"]


def _quick_feasibility(
    project: Dict[str, Any],
    matches: List[MatchDef],
    sessions: List[Dict[str, Any]],
    venues: Dict[str, List[VenueRef]],
    allow_multiple: bool,
) -> None:
    total_slots = len(sessions) * (len(venues["men"]) + len(venues["women"]))
    if total_slots < len(matches):
        raise EngineError(
            "可用时段与场地数量不足",
            {
                "matches": len(matches),
                "slots": total_slots,
                "hint": "请增加比赛日期、场次或场地",
            },
        )

    for match in matches:
        allowed = [
            venue
            for venue in venues[match.gender]
            if venue.zone_id in match.allowed_zone_ids
        ]
        if not allowed:
            raise EngineError(
                f"{match.team_a.name} 对 {match.team_b.name} 找不到可用场地",
                {"hint": "请确认两队所在赛区都配置了对应性别场地"},
            )

    team_match_counts: Counter[str] = Counter()
    for match in matches:
        team_match_counts[match.team_a.id] += 1
        team_match_counts[match.team_b.id] += 1
    date_count = len(project.get("dates", []))
    session_count = len(sessions)
    team_map = _team_map(project)
    for team_id, count in team_match_counts.items():
        if not allow_multiple and count > date_count:
            team = team_map[team_id]
            raise EngineError(
                f"{team.name} 共有 {count} 场比赛，但只有 {date_count} 个比赛日且设置为每天最多一场",
                {"hint": "请允许一天多赛，或增加比赛日期"},
            )
        if count > date_count * session_count:
            team = team_map[team_id]
            raise EngineError(
                f"{team.name} 共有 {count} 场比赛，超过可用（日期 × 场次）容量",
                {"hint": "请增加比赛日期或场次"},
            )


class _ScheduleState:
    """增量维护的排期状态，支持 O(1) 放置与回滚。"""

    __slots__ = ("team_slot", "team_date_zone", "team_date_sessions", "occupied", "team_date_count")

    def __init__(self) -> None:
        self.team_slot: set[Tuple[str, str]] = set()
        self.team_date_zone: Dict[Tuple[str, str], str] = {}
        self.team_date_sessions: Dict[Tuple[str, str], List[Dict[str, Any]]] = defaultdict(list)
        self.occupied: set[int] = set()
        self.team_date_count: Counter[Tuple[str, str]] = Counter()

    @classmethod
    def empty(cls) -> "_ScheduleState":
        return cls()

    def can_place(self, match: MatchDef, slot: Dict[str, Any], allow_multiple: bool) -> bool:
        if slot["index"] in self.occupied:
            return False
        if match.gender != slot["venue"].gender:
            return False
        venue_zone = slot["venue"].zone_id
        if venue_zone not in match.allowed_zone_ids:
            return False
        session_id = slot["session"]["id"]
        date_id = slot["date_id"]
        for team_id in match.team_ids:
            if (team_id, session_id) in self.team_slot:
                return False
            key = (team_id, date_id)
            if not allow_multiple and self.team_date_count[key] >= 1:
                return False
            previous_zone = self.team_date_zone.get(key)
            if previous_zone and previous_zone != venue_zone:
                return False
            for previous_session in self.team_date_sessions.get(key, ()):
                if _sessions_overlap(previous_session, slot["session"]):
                    return False
        return True

    def place(self, match: MatchDef, slot: Dict[str, Any]) -> None:
        self.occupied.add(slot["index"])
        session_id = slot["session"]["id"]
        date_id = slot["date_id"]
        venue_zone = slot["venue"].zone_id
        for team_id in match.team_ids:
            self.team_slot.add((team_id, session_id))
            key = (team_id, date_id)
            self.team_date_zone[key] = venue_zone
            self.team_date_sessions[key].append(slot["session"])
            self.team_date_count[key] += 1

    def undo(self, match: MatchDef, slot: Dict[str, Any]) -> None:
        self.occupied.discard(slot["index"])
        session_id = slot["session"]["id"]
        date_id = slot["date_id"]
        venue_zone = slot["venue"].zone_id
        for team_id in match.team_ids:
            self.team_slot.discard((team_id, session_id))
            key = (team_id, date_id)
            sessions = self.team_date_sessions.get(key, [])
            if sessions:
                try:
                    sessions.remove(slot["session"])
                except ValueError:
                    pass
            self.team_date_count[key] -= 1
            if self.team_date_count[key] <= 0:
                self.team_date_count.pop(key, None)
            if not sessions:
                self.team_date_sessions.pop(key, None)
                self.team_date_zone.pop(key, None)
            else:
                self.team_date_zone[key] = venue_zone


def _build_slots(project: Dict[str, Any], sessions: List[Dict[str, Any]], venues: Dict[str, List[VenueRef]]) -> List[Dict[str, Any]]:
    slots: List[Dict[str, Any]] = []
    for session in sessions:
        for gender in GENDERS:
            for venue in venues[gender]:
                slots.append(
                    {
                        "index": len(slots),
                        "id": f"{session['id']}__{venue.id}",
                        "session_id": session["id"],
                        "date_id": session["date_id"],
                        "date": session["date"],
                        "date_iso": session["date_iso"],
                        "date_label": session["date_label"],
                        "weekday": session["weekday"],
                        "weekday_label": session["weekday_label"],
                        "is_friday": session["is_friday"],
                        "session": session,
                        "venue": venue,
                        "gender": gender,
                    }
                )
    return slots


def _prepare_domains(matches: List[MatchDef], slots: List[Dict[str, Any]]) -> Dict[str, List[int]]:
    """每场比赛可用的时段下标，只算一次，供后续反复构建使用。"""
    domains: Dict[str, List[int]] = {}
    for match in matches:
        allowed = set(match.allowed_zone_ids)
        domains[match.id] = [
            slot["index"]
            for slot in slots
            if slot["gender"] == match.gender and slot["venue"].zone_id in allowed
        ]
    return domains


def _travel_teams(match: MatchDef, slot: Dict[str, Any]) -> List[TeamRef]:
    """返回该场比赛中需要在“外赛区”作赛的队伍（场地不属于本队赛区）。"""
    venue_zone = slot["venue"].zone_id
    return [team for team in (match.team_a, match.team_b) if team.zone_id != venue_zone]


def _slot_penalty(match: MatchDef, slot: Dict[str, Any], cross_counts: Counter) -> int:
    """把这场比赛放到该时段后，新增的周五跨赛区分数（仅周五才有惩罚）。"""
    if not slot["is_friday"]:
        return 0
    total = 0
    for team in _travel_teams(match, slot):
        count = cross_counts.get(team.id, 0)
        total += (count + 1) ** CROSS_ZONE_EXPONENT - count ** CROSS_ZONE_EXPONENT
    return total


def _apply_cross_penalty(match: MatchDef, slot: Dict[str, Any], cross_counts: Counter, sign: int) -> None:
    if not slot["is_friday"]:
        return
    for team in _travel_teams(match, slot):
        if sign > 0:
            cross_counts[team.id] += 1
        else:
            cross_counts[team.id] -= 1
            if cross_counts[team.id] <= 0:
                cross_counts.pop(team.id, None)


def _pair_penalty(counts: Counter, pairs: Sequence[Tuple[MatchDef, Dict[str, Any]]]) -> int:
    """连续放置若干场比赛新增的周五跨赛区分数（按队伍精确累加）。"""
    local: Dict[str, int] = {}
    for match, slot in pairs:
        for team in _travel_teams(match, slot):
            if team.id not in local:
                local[team.id] = counts.get(team.id, 0)
    total = 0
    for match, slot in pairs:
        if not slot["is_friday"]:
            continue
        for team in _travel_teams(match, slot):
            current = local.get(team.id, 0)
            total += (current + 1) ** CROSS_ZONE_EXPONENT - current ** CROSS_ZONE_EXPONENT
            local[team.id] = current + 1
    return total


def _construct_schedule(
    matches: List[MatchDef],
    slots: List[Dict[str, Any]],
    domains: Dict[str, List[int]],
    allow_multiple: bool,
    rng: random.Random,
) -> Optional[Tuple[Dict[str, Dict[str, Any]], _ScheduleState, Counter]]:
    """一遍式随机构造：约束最紧的比赛优先，跨赛区比赛优先避开周五。"""
    state = _ScheduleState.empty()
    assignment: Dict[str, Dict[str, Any]] = {}
    cross_counts: Counter = Counter()
    loads: Counter = Counter()
    for match in matches:
        for team_id in match.team_ids:
            loads[team_id] += 1

    order = sorted(
        matches,
        key=lambda match: (
            len(match.allowed_zone_ids),
            -min(loads[match.team_a.id], loads[match.team_b.id]),
            rng.random(),
        ),
    )

    for match in order:
        candidates: List[Tuple[float, int]] = []
        for index in domains[match.id]:
            slot = slots[index]
            if not state.can_place(match, slot, allow_multiple):
                continue
            day_cost = state.team_date_count[(match.team_a.id, slot["date_id"])]
            day_cost += state.team_date_count[(match.team_b.id, slot["date_id"])]
            cost = _slot_penalty(match, slot, cross_counts) + day_cost * 25 + rng.random() * 2
            candidates.append((cost, index))
        if not candidates:
            return None
        candidates.sort()
        picked = candidates[0][1]
        # 少量次优选择，保证 50 套方案彼此不同
        if len(candidates) > 1 and rng.random() < 0.22:
            picked = candidates[rng.randrange(1, min(4, len(candidates)))][1]
        slot = slots[picked]
        state.place(match, slot)
        assignment[match.id] = slot
        _apply_cross_penalty(match, slot, cross_counts, 1)
    return assignment, state, cross_counts


def _is_cross_friday(match: MatchDef, slot: Dict[str, Any]) -> bool:
    return bool(slot["is_friday"]) and bool(_travel_teams(match, slot))


def _rebuild_state(
    matches: List[MatchDef],
    assignment: Dict[str, Dict[str, Any]],
) -> Tuple[_ScheduleState, Counter]:
    state = _ScheduleState.empty()
    cross_counts: Counter = Counter()
    for match in matches:
        slot = assignment.get(match.id)
        if not slot:
            continue
        state.place(match, slot)
        _apply_cross_penalty(match, slot, cross_counts, 1)
    return state, cross_counts


def _worst_teams(match: MatchDef, slot: Dict[str, Any], cross_counts: Counter) -> int:
    """该场比赛涉及的“跨赛区队伍”当前次数（越大越优先调整）。"""
    return max((cross_counts.get(team.id, 0) for team in _travel_teams(match, slot)), default=0)


def _improve_schedule(
    matches: List[MatchDef],
    slots: List[Dict[str, Any]],
    domains: Dict[str, List[int]],
    allow_multiple: bool,
    assignment: Dict[str, Dict[str, Any]],
    state: _ScheduleState,
    cross_counts: Counter,
    rng: random.Random,
    passes: int = 6,
) -> int:
    """局部搜索（第一次调整）：把周五的跨赛区比赛搬到更优时段。

    优先处理“次数最多的队伍”，并把两次方增量作为唯一主目标，
    直到一轮下来没有任何改进为止。
    """
    moves = 0
    for _ in range(passes):
        pending = [match for match in matches if _is_cross_friday(match, assignment[match.id])]
        if not pending:
            break
        # 次数最多的队伍优先处理，避免平均用力
        pending.sort(key=lambda match: -_worst_teams(match, assignment[match.id], cross_counts))
        improved_this_pass = 0
        for match in pending:
            current = assignment[match.id]
            if not _is_cross_friday(match, current):
                continue
            state.undo(match, current)
            _apply_cross_penalty(match, current, cross_counts, -1)

            def cost(slot: Dict[str, Any]) -> float:
                day_cost = state.team_date_count[(match.team_a.id, slot["date_id"])]
                day_cost += state.team_date_count[(match.team_b.id, slot["date_id"])]
                return _slot_penalty(match, slot, cross_counts) + day_cost * 6

            best_slot = current
            best_cost = cost(current)
            for index in domains[match.id]:
                if index == current["index"]:
                    continue
                slot = slots[index]
                if not state.can_place(match, slot, allow_multiple):
                    continue
                candidate_cost = cost(slot)
                if candidate_cost < best_cost:
                    best_cost = candidate_cost
                    best_slot = slot
            state.place(match, best_slot)
            assignment[match.id] = best_slot
            _apply_cross_penalty(match, best_slot, cross_counts, 1)
            if best_slot is not current:
                moves += 1
                improved_this_pass += 1
        if not improved_this_pass:
            break
    return moves


def _swap_improve(
    matches: List[MatchDef],
    slots: List[Dict[str, Any]],
    domains: Dict[str, List[int]],
    allow_multiple: bool,
    assignment: Dict[str, Dict[str, Any]],
    state: _ScheduleState,
    cross_counts: Counter,
    rng: random.Random,
    passes: int = 2,
) -> int:
    """局部搜索（第二次调整）：把周五场次与非周五场次对调。

    优先与“同赛区比赛”交换 —— 同赛区比赛放到周五永远不计分，
    因此这种交换几乎总能消除一次周五跨赛区出行。
    """
    domain_sets = {match.id: set(domains[match.id]) for match in matches}
    same_zone_matches = [match for match in matches if match.team_a.zone_id == match.team_b.zone_id]
    cross_zone_matches = [match for match in matches if match.team_a.zone_id != match.team_b.zone_id]
    partners_all = same_zone_matches + cross_zone_matches
    swaps = 0
    for _ in range(passes):
        pending = [match for match in matches if _is_cross_friday(match, assignment[match.id])]
        if not pending:
            break
        pending.sort(key=lambda match: -_worst_teams(match, assignment[match.id], cross_counts))
        improved_this_pass = 0
        for first in pending:
            first_slot = assignment[first.id]
            if not _is_cross_friday(first, first_slot):
                continue
            # 先扫同赛区比赛（交换后对方零代价），再扫其他跨赛区比赛
            for second in partners_all:
                if second.id == first.id:
                    continue
                second_slot = assignment[second.id]
                if second_slot["is_friday"]:
                    continue
                if second_slot["index"] not in domain_sets[first.id]:
                    continue
                if first_slot["index"] not in domain_sets[second.id]:
                    continue

                state.undo(first, first_slot)
                _apply_cross_penalty(first, first_slot, cross_counts, -1)
                state.undo(second, second_slot)
                _apply_cross_penalty(second, second_slot, cross_counts, -1)
                before = _pair_penalty(cross_counts, ((first, first_slot), (second, second_slot)))
                after = _pair_penalty(cross_counts, ((first, second_slot), (second, first_slot)))

                accepted = False
                if after < before and state.can_place(first, second_slot, allow_multiple):
                    state.place(first, second_slot)
                    if state.can_place(second, first_slot, allow_multiple):
                        state.place(second, first_slot)
                        assignment[first.id] = second_slot
                        assignment[second.id] = first_slot
                        _apply_cross_penalty(first, second_slot, cross_counts, 1)
                        _apply_cross_penalty(second, first_slot, cross_counts, 1)
                        accepted = True
                    else:
                        state.undo(first, second_slot)
                if accepted:
                    swaps += 1
                    improved_this_pass += 1
                    break
                state.place(first, first_slot)
                state.place(second, second_slot)
                _apply_cross_penalty(first, first_slot, cross_counts, 1)
                _apply_cross_penalty(second, second_slot, cross_counts, 1)
        if not improved_this_pass:
            break
    return swaps


def _perturb(
    matches: List[MatchDef],
    slots: List[Dict[str, Any]],
    domains: Dict[str, List[int]],
    allow_multiple: bool,
    assignment: Dict[str, Dict[str, Any]],
    state: _ScheduleState,
    cross_counts: Counter,
    rng: random.Random,
    strength: int,
    samples: int = 24,
) -> int:
    """随机挪动若干场比赛，用于跳出局部最优（迭代局部搜索的扰动步）。"""
    moved = 0
    if not matches:
        return 0
    for _ in range(max(1, strength)):
        match = matches[rng.randrange(len(matches))]
        current = assignment[match.id]
        state.undo(match, current)
        _apply_cross_penalty(match, current, cross_counts, -1)
        domain = domains[match.id]
        target = None
        for _ in range(min(samples, len(domain))):
            slot = slots[domain[rng.randrange(len(domain))]]
            if slot["index"] == current["index"]:
                continue
            if state.can_place(match, slot, allow_multiple):
                target = slot
                break
        chosen = target or current
        state.place(match, chosen)
        assignment[match.id] = chosen
        _apply_cross_penalty(match, chosen, cross_counts, 1)
        if target is not None:
            moved += 1
    return moved


def _repair_attempt(
    matches: List[MatchDef],
    slots: List[Dict[str, Any]],
    domains: Dict[str, List[int]],
    allow_multiple: bool,
    rng: random.Random,
    node_limit: int = 20000,
) -> Optional[Dict[str, Dict[str, Any]]]:
    """有界随机回溯，用于构造式搜索连续失败时的兜底。"""
    state = _ScheduleState.empty()
    assignment: Dict[str, Dict[str, Any]] = {}
    nodes = 0

    def search(unassigned: List[MatchDef]) -> bool:
        nonlocal nodes
        nodes += 1
        if nodes > node_limit:
            return False
        if not unassigned:
            return True
        best_match: Optional[MatchDef] = None
        best_slots: List[Dict[str, Any]] = []
        for match in unassigned:
            feasible = [
                slots[index]
                for index in domains[match.id]
                if state.can_place(match, slots[index], allow_multiple)
            ]
            if not feasible:
                return False
            if best_match is None or len(feasible) < len(best_slots):
                best_match = match
                best_slots = feasible
        assert best_match is not None
        rng.shuffle(best_slots)
        for slot in best_slots:
            state.place(best_match, slot)
            assignment[best_match.id] = slot
            next_unassigned = [match for match in unassigned if match.id != best_match.id]
            if search(next_unassigned):
                return True
            assignment.pop(best_match.id, None)
            state.undo(best_match, slot)
        return False

    ordered = list(matches)
    rng.shuffle(ordered)
    return assignment if search(ordered) else None


def score_schedule(
    project: Dict[str, Any],
    matches: List[MatchDef],
    assignment: Dict[str, Dict[str, Any]],
) -> Dict[str, Any]:
    """Score one complete schedule（分数越低越优）。

    统计口径：某队在“周五”到本队赛区之外的场地比赛记 1 次跨赛区出行；
    若某队累计 n 次，则记 n × n × n × n 分（n 的 4 次方）。
    全部队伍累加得到方案总分。
    """
    date_map = {str(item.get("id")): _parse_date(item.get("date")) for item in project.get("dates", [])}

    def is_friday(slot: Dict[str, Any]) -> bool:
        flag = slot.get("is_friday")
        if flag is not None:
            return bool(flag)
        played = date_map.get(slot.get("date_id"))
        return played is not None and played.weekday() == FRIDAY_WEEKDAY

    counts: Counter = Counter()
    names: Dict[str, str] = {}
    zone_names: Dict[str, str] = {}
    events: List[Dict[str, Any]] = []
    friday_match_count = 0
    cross_zone_match_count = 0

    for match in matches:
        slot = assignment.get(match.id)
        if not slot:
            continue
        for team in (match.team_a, match.team_b):
            names[team.id] = team.name
            zone_names[team.id] = team.zone_name
        if match.team_a.zone_id != match.team_b.zone_id:
            cross_zone_match_count += 1
        if not is_friday(slot):
            continue
        friday_match_count += 1
        venue_zone = slot["venue"].zone_id
        for team in (match.team_a, match.team_b):
            if team.zone_id == venue_zone:
                continue
            opponent = match.team_b if team is match.team_a else match.team_a
            counts[team.id] += 1
            nth = counts[team.id]
            cumulative = nth ** CROSS_ZONE_EXPONENT
            events.append(
                {
                    "teamId": team.id,
                    "teamName": team.name,
                    "zoneId": team.zone_id,
                    "zoneName": team.zone_name,
                    "gender": match.gender,
                    "genderLabel": GENDER_LABELS[match.gender],
                    "groupName": match.group_name,
                    "matchId": match.id,
                    "opponentId": opponent.id,
                    "opponentName": opponent.name,
                    "date": slot.get("date_iso", ""),
                    "dateLabel": slot.get("date_label", ""),
                    "weekdayLabel": slot.get("weekday_label", WEEKDAY_LABELS[FRIDAY_WEEKDAY]),
                    "sessionName": slot.get("session", {}).get("name", ""),
                    "start": slot.get("session", {}).get("start", ""),
                    "end": slot.get("session", {}).get("end", ""),
                    "venueId": slot["venue"].id,
                    "venueName": slot["venue"].name,
                    "venueZoneId": venue_zone,
                    "venueZoneName": slot["venue"].zone_name,
                    "nth": nth,
                    "points": cumulative,
                    "cumulativePoints": cumulative,
                    "increment": cumulative - (nth - 1) ** CROSS_ZONE_EXPONENT,
                }
            )

    team_scores = {team_id: value ** CROSS_ZONE_EXPONENT for team_id, value in counts.items()}
    teams = [
        {
            "teamId": team_id,
            "teamName": names.get(team_id, team_id),
            "zoneName": zone_names.get(team_id, ""),
            "fridayCrossCount": count,
            "points": count ** CROSS_ZONE_EXPONENT,
        }
        for team_id, count in sorted(counts.items(), key=lambda item: (-item[1], names.get(item[0], "")))
    ]
    friday_dates: List[Dict[str, str]] = []
    for item in project.get("dates", []):
        try:
            parsed = _parse_date(item.get("date"))
        except EngineError:
            continue
        if parsed.weekday() == FRIDAY_WEEKDAY:
            friday_dates.append(
                {
                    "dateId": str(item.get("id", "")),
                    "date": str(item.get("date", "")),
                    "label": str(item.get("label") or item.get("date", "")),
                }
            )
    friday_dates.sort(key=lambda item: item["date"])
    return {
        "total": sum(team_scores.values()),
        "teamScores": team_scores,
        "teams": teams,
        "events": events,
        "fridayDates": friday_dates,
        "fridayCrossCount": sum(counts.values()),
        "maxTeamCount": max(counts.values(), default=0),
        "penalisedTeamCount": sum(1 for value in counts.values() if value),
        "crossZoneMatches": cross_zone_match_count,
        "fridayMatchCount": friday_match_count,
        "formula": "总分 = Σ 各队 n × n × n × n",
        "rule": "周五跨赛区 n 次记 n×n×n×n 分，分数越低越优",
    }


def _max_day_load(project: Dict[str, Any], matches: List[MatchDef], assignment: Dict[str, Dict[str, Any]]) -> int:
    """同一支队伍单日最多要打几场（用于同分方案的次级排序）。"""
    date_map = {str(item.get("id")): _parse_date(item.get("date")) for item in project.get("dates", [])}
    day_counts: Counter[Tuple[str, date]] = Counter()
    for match in matches:
        slot = assignment.get(match.id)
        if not slot:
            continue
        played = date_map.get(slot["date_id"])
        if played:
            for team_id in match.team_ids:
                day_counts[(team_id, played)] += 1
    return max(day_counts.values(), default=0)


def _schedule_sort_key(
    project: Dict[str, Any],
    matches: List[MatchDef],
    assignment: Dict[str, Dict[str, Any]],
    score: Dict[str, Any],
) -> Tuple[Any, ...]:
    """由低向高排序：总分越低越好，其次周五跨赛区总次数、单日最密集场次。"""
    return (
        score["total"],
        score.get("fridayCrossCount", 0),
        _max_day_load(project, matches, assignment),
        len(assignment),
    )


def _rank_candidates(
    project: Dict[str, Any],
    matches: List[MatchDef],
    candidates: List[Dict[str, Any]],
) -> List[Dict[str, Any]]:
    """统一排序口径，保证方案列表顺序与裁判筛选顺序完全一致。"""
    return sorted(
        candidates,
        key=lambda item: _schedule_sort_key(project, matches, item["assignment"], item["score"]),
    )


def _penalty_total(counts: Counter) -> int:
    return sum(value ** CROSS_ZONE_EXPONENT for value in counts.values())


def _score_lower_bound(
    project: Dict[str, Any],
    matches: List[MatchDef],
    slots: List[Dict[str, Any]],
    allow_multiple: bool,
) -> int:
    """评分的理论下界，用来判断“还能不能更低”。

    思路：先算每个日期最多能排多少场（场地数 × 场次数；一天最多一场时受队伍数/2 限制），
    得到“非周五最多能吸收多少场”，剩下必须落在周五；
    周五只有同赛区比赛不计分，其余每场至少产生 1 次跨赛区出行；
    这些出行在最理想的分散情况下对应的分数，就是下界。
    """
    per_gender: Dict[str, Dict[str, Any]] = {}
    for match in matches:
        info = per_gender.get(match.gender)
        if info is None:
            info = {"matches": 0, "cross": 0, "teams": set(), "capacity": {}}
            per_gender[match.gender] = info
        info["matches"] += 1
        if match.team_a.zone_id != match.team_b.zone_id:
            info["cross"] += 1
        info["teams"].update(match.team_ids)
    for slot in slots:
        info = per_gender.get(slot["gender"])
        if info is None:
            continue
        key = (slot["date_id"], bool(slot["is_friday"]))
        info["capacity"][key] = info["capacity"].get(key, 0) + 1

    total_bound = 0
    for info in per_gender.values():
        team_count = len(info["teams"])
        if not team_count:
            continue
        date_capacity: Dict[str, int] = {}
        friday_flag: Dict[str, bool] = {}
        for (date_id, is_friday), count in info["capacity"].items():
            cap = count if allow_multiple else min(count, team_count // 2)
            date_capacity[date_id] = date_capacity.get(date_id, 0) + cap
            friday_flag[date_id] = is_friday
        non_friday_capacity = sum(
            cap for date_id, cap in date_capacity.items() if not friday_flag[date_id]
        )
        forced_friday = max(0, info["matches"] - non_friday_capacity)
        same_zone = info["matches"] - info["cross"]
        forced_trips = min(max(0, forced_friday - same_zone), info["cross"])
        quotient, remainder = divmod(forced_trips, team_count)
        total_bound += (
            remainder * (quotient + 1) ** CROSS_ZONE_EXPONENT
            + (team_count - remainder) * quotient ** CROSS_ZONE_EXPONENT
        )
    return total_bound


def _intensify(
    project: Dict[str, Any],
    matches: List[MatchDef],
    slots: List[Dict[str, Any]],
    domains: Dict[str, List[int]],
    allow_multiple: bool,
    candidates: List[Dict[str, Any]],
    rng: random.Random,
    deadline: float,
    lower_bound: int = 0,
    top_n: int = 16,
    max_rounds: int = 120,
) -> Dict[str, Any]:
    """二次调整：对较优方案做“扰动 → 重新搬迁 → 重新交换”的迭代局部搜索。

    单套方案的局部搜索容易卡在局部最优（例如两队各 1 次、总量刚好多出 2 分），
    先随机挪动几场比赛跳出当前局面，再完整跑一遍局部搜索，
    只有分数下降才接受，因此最终分数单调不升。
    """
    stats = {"ilsRounds": 0, "ilsAccepted": 0, "ilsGain": 0, "ilsCandidates": 0, "lowerBound": lower_bound}
    if not candidates:
        return stats

    ordered = sorted(
        candidates,
        key=lambda item: (item["score"]["total"], item["score"].get("fridayCrossCount", 0)),
    )
    base_total = ordered[0]["score"]["total"]
    stats["scoreBefore"] = base_total
    stats["scoreAfter"] = base_total
    # 已经达到理论下界（常见情况是 0 分），二次调整不可能再降分，直接返回。
    if base_total <= max(0, lower_bound):
        return stats

    for candidate in ordered[: max(1, top_n)]:
        if time.perf_counter() > deadline:
            break
        stats["ilsCandidates"] += 1
        current = dict(candidate["assignment"])
        current_total = candidate["score"]["total"]
        dirty = False

        for _ in range(max_rounds):
            if time.perf_counter() > deadline:
                break
            if current_total <= lower_bound:
                break
            stats["ilsRounds"] += 1
            trial = dict(current)
            state, counts = _rebuild_state(matches, trial)
            _perturb(
                matches, slots, domains, allow_multiple, trial, state, counts, rng,
                strength=max(2, min(8, len(matches) // 12)),
            )
            _improve_schedule(matches, slots, domains, allow_multiple, trial, state, counts, rng, passes=4)
            _swap_improve(matches, slots, domains, allow_multiple, trial, state, counts, rng, passes=2)
            trial_total = _penalty_total(counts)
            if trial_total >= current_total:
                continue
            stats["ilsAccepted"] += 1
            stats["ilsGain"] += current_total - trial_total
            current = trial
            current_total = trial_total
            candidate["assignment"] = trial
            dirty = True

        if dirty:
            candidate["score"] = score_schedule(project, matches, candidate["assignment"])

    # 扰动可能把两套方案调整成同一套，去重并保留分数更低的一份
    unique: List[Dict[str, Any]] = []
    seen_keys: set[Tuple[Tuple[str, int], ...]] = set()
    for item in sorted(candidates, key=lambda entry: entry["score"]["total"]):
        key = tuple(sorted((match_id, slot["index"]) for match_id, slot in item["assignment"].items()))
        if key in seen_keys:
            continue
        seen_keys.add(key)
        unique.append(item)
    candidates[:] = unique

    best_total = min(item["score"]["total"] for item in candidates)
    stats["ilsGain"] = max(0, stats["ilsGain"])
    stats["scoreBefore"] = base_total
    stats["scoreAfter"] = best_total
    return stats


def _generate_schedule_candidates(
    project: Dict[str, Any],
    draw: Dict[str, Any],
    allow_multiple_per_day: bool,
    desired_candidates: int = DEFAULT_CANDIDATE_COUNT,
    random_seed: Optional[int] = None,
) -> Tuple[List[MatchDef], List[Dict[str, Any]], int, Dict[str, Any]]:
    sessions, venues = _setup_validation(project)
    matches = build_matches(project, draw)
    _quick_feasibility(project, matches, sessions, venues, allow_multiple_per_day)
    slots = _build_slots(project, sessions, venues)
    domains = _prepare_domains(matches, slots)
    rng = random.Random(random_seed if random_seed is not None else secrets.randbits(64))

    candidates: List[Dict[str, Any]] = []
    seen: set[Tuple[Tuple[str, int], ...]] = set()

    def register(assignment: Dict[str, Dict[str, Any]], improved: int = 0) -> bool:
        key = tuple(sorted((match_id, slot["index"]) for match_id, slot in assignment.items()))
        if key in seen:
            return False
        seen.add(key)
        candidates.append(
            {
                "assignment": assignment,
                "score": score_schedule(project, matches, assignment),
                "improvedMoves": improved,
            }
        )
        return True

    started = time.perf_counter()
    build_deadline = started + SCHEDULE_TIME_BUDGET * 0.6
    deadline = started + SCHEDULE_TIME_BUDGET
    attempts = 0
    max_attempts = max(200, desired_candidates * 30)

    while len(candidates) < desired_candidates and attempts < max_attempts:
        if time.perf_counter() > build_deadline:
            break
        # 极端紧凑的赛程里成功率极低，尝试太多次只会让用户干等，提前收敛。
        if attempts >= 900 and len(candidates) < 3:
            break
        attempts += 1
        built = _construct_schedule(matches, slots, domains, allow_multiple_per_day, rng)
        if built is None:
            continue
        assignment, state, cross_counts = built
        improved = _improve_schedule(
            matches, slots, domains, allow_multiple_per_day, assignment, state, cross_counts, rng
        )
        improved += _swap_improve(
            matches, slots, domains, allow_multiple_per_day, assignment, state, cross_counts, rng
        )
        register(assignment, improved)

    # 容量非常紧张时构造式搜索容易失败，用回溯补齐少量方案，保证裁判有多套可选。
    if len(candidates) < min(8, desired_candidates):
        repair_deadline = min(build_deadline, time.perf_counter() + 2.5)
        for _ in range(3):
            if time.perf_counter() > repair_deadline:
                break
            assignment = _repair_attempt(
                matches, slots, domains, allow_multiple_per_day, rng, node_limit=6000
            )
            if not assignment:
                continue
            state, cross_counts = _rebuild_state(matches, assignment)
            improved = _improve_schedule(
                matches, slots, domains, allow_multiple_per_day, assignment, state, cross_counts, rng, passes=2
            )
            register(assignment, improved)

    lower_bound = _score_lower_bound(project, matches, slots, allow_multiple_per_day)
    optimization = {
        "ilsRounds": 0,
        "ilsAccepted": 0,
        "ilsGain": 0,
        "ilsCandidates": 0,
        "scoreBefore": 0,
        "scoreAfter": 0,
        "lowerBound": lower_bound,
    }
    if candidates:
        optimization = _intensify(
            project, matches, slots, domains, allow_multiple_per_day, candidates, rng, deadline, lower_bound
        )
        optimization["attempts"] = attempts
    if not candidates:
        raise EngineError(
            "无法在现有日期、场次和场地条件下排完全部比赛",
            {
                "hint": "可尝试允许一天多赛、增加比赛日期/场次/场地，或检查队伍数量",
                "matches": len(matches),
                "slots": len(slots),
            },
        )
    return matches, candidates, attempts, optimization


def _build_schedule_payload(
    project: Dict[str, Any],
    matches: List[MatchDef],
    candidate: Dict[str, Any],
    candidates: List[Dict[str, Any]],
    attempts: int,
    allow_multiple_per_day: bool,
    optimization: Optional[Dict[str, Any]] = None,
) -> Dict[str, Any]:
    assignment = candidate["assignment"]

    scheduled_matches: List[Dict[str, Any]] = []
    for match in matches:
        slot = assignment[match.id]
        scheduled_matches.append(
            {
                "id": match.id,
                "gender": match.gender,
                "genderLabel": GENDER_LABELS[match.gender],
                "groupId": match.group_id,
                "groupName": match.group_name,
                "teamA": {
                    "id": match.team_a.id,
                    "name": match.team_a.name,
                    "zoneId": match.team_a.zone_id,
                    "zoneName": match.team_a.zone_name,
                    "seed": match.team_a.seed,
                },
                "teamB": {
                    "id": match.team_b.id,
                    "name": match.team_b.name,
                    "zoneId": match.team_b.zone_id,
                    "zoneName": match.team_b.zone_name,
                    "seed": match.team_b.seed,
                },
                "dateId": slot["date_id"],
                "date": slot["date_iso"],
                "dateLabel": slot["date_label"],
                "weekday": slot["weekday"],
                "weekdayLabel": slot["weekday_label"],
                "isFriday": bool(slot["is_friday"]),
                "sessionId": slot["session"]["id"],
                "sessionName": slot["session"]["name"],
                "start": slot["session"]["start"],
                "end": slot["session"]["end"],
                "venueId": slot["venue"].id,
                "venueName": slot["venue"].name,
                "zoneId": slot["venue"].zone_id,
                "zoneName": slot["venue"].zone_name,
                "slotId": slot["id"],
            }
        )
    scheduled_matches.sort(
        key=lambda match: (
            match["date"],
            match["start"],
            GENDERS.index(match["gender"]),
            match["zoneName"],
            match["venueName"],
        )
    )
    all_scores = [item["score"]["total"] for item in candidates]
    candidate_stats = [
        {
            "score": item["score"]["total"],
            "fridayCrossCount": item["score"].get("fridayCrossCount", 0),
            "maxDayLoad": _max_day_load(project, matches, item["assignment"]),
        }
        for item in candidates
    ]
    return {
        "createdAt": datetime.now().isoformat(timespec="seconds"),
        "allowMultiplePerDay": bool(allow_multiple_per_day),
        "matches": scheduled_matches,
        "score": candidate["score"]["total"],
        "scoreDetails": candidate["score"],
        "candidatesGenerated": len(candidates),
        "candidateScores": all_scores,
        "candidateStats": candidate_stats,
        "attempts": attempts,
        "bestScore": all_scores[0] if all_scores else candidate["score"]["total"],
        "scoreDirection": "asc",
        "scoringRule": "周五跨赛区比赛 n 次记 n×n×n×n 分，分数越低越优",
        "optimization": optimization or {},
    }


def schedule_matches(
    project: Dict[str, Any],
    draw: Dict[str, Any],
    allow_multiple_per_day: bool,
    desired_candidates: int = DEFAULT_CANDIDATE_COUNT,
    random_seed: Optional[int] = None,
) -> Dict[str, Any]:
    matches, candidates, attempts, optimization = _generate_schedule_candidates(
        project, draw, allow_multiple_per_day, desired_candidates, random_seed
    )
    ranked = _rank_candidates(project, matches, candidates)
    return _build_schedule_payload(
        project, matches, ranked[0], ranked, attempts, allow_multiple_per_day, optimization
    )


def schedule_with_referees(
    project: Dict[str, Any],
    draw: Dict[str, Any],
    allow_multiple_per_day: bool,
    desired_candidates: int = DEFAULT_CANDIDATE_COUNT,
    random_seed: Optional[int] = None,
) -> Dict[str, Any]:
    """按评分由低向高选取第一套能完整安排义务裁判的赛程。"""
    matches, candidates, attempts, optimization = _generate_schedule_candidates(
        project, draw, allow_multiple_per_day, desired_candidates, random_seed
    )
    ranked = _rank_candidates(project, matches, candidates)
    top_score = ranked[0]["score"]["total"]
    failures: List[Dict[str, Any]] = []
    for rank, candidate in enumerate(ranked, start=1):
        schedule = _build_schedule_payload(
            project, matches, candidate, ranked, attempts, allow_multiple_per_day, optimization
        )
        try:
            referees = assign_referees(project, schedule)
        except EngineError as exc:
            failures.append(
                {
                    "rank": rank,
                    "score": candidate["score"]["total"],
                    "error": exc.message,
                }
            )
            continue
        schedule["refereeSelection"] = {
            "selectedRank": rank,
            "candidatesTried": rank,
            "candidatesTotal": len(ranked),
            "failedCandidates": len(failures),
            "topCandidateScore": top_score,
            "selectedScore": candidate["score"]["total"],
            "scoreDirection": "asc",
        }
        return {"schedule": schedule, "referees": referees}

    raise EngineError(
        "已按评分由低向高尝试全部赛程，但仍无法完成义务裁判安排",
        {
            "candidatesTried": len(ranked),
            "topCandidateScore": top_score,
            "lastFailure": failures[-1]["error"] if failures else "",
            "hint": "请增加裁判可用的比赛日期、场次或场地，或检查同一时段可执裁的裁判数量",
        },
    )


def _referee_eligibility(
    match: Dict[str, Any],
    referee_team: TeamRef,
    team_schedule: Dict[str, List[Dict[str, Any]]],
) -> bool:
    if referee_team.id in (match["teamA"]["id"], match["teamB"]["id"]):
        return False
    day_matches = [item for item in team_schedule.get(referee_team.id, []) if item["date"] == match["date"]]
    if day_matches:
        # On a match day the referee must stay in the zone where their team plays.
        if any(item["zoneId"] != match["zoneId"] for item in day_matches):
            return False
        target_start = _minutes(match["start"])
        target_end = _minutes(match["end"])
        for item in day_matches:
            if item["sessionId"] == match["sessionId"]:
                return False
            item_start = _minutes(item["start"])
            item_end = _minutes(item["end"])
            if item_start < target_end and target_start < item_end:
                return False
        return True
    # With no match for their own team that day, the referee must stay in their home zone.
    return match["zoneId"] == referee_team.zone_id


class _Edge:
    __slots__ = ("to", "rev", "cap", "cost", "original")

    def __init__(self, to: int, rev: int, cap: int, cost: int):
        self.to = to
        self.rev = rev
        self.cap = cap
        self.cost = cost
        self.original = cap


def _add_edge(graph: List[List[_Edge]], source: int, target: int, cap: int, cost: int) -> _Edge:
    forward = _Edge(target, len(graph[target]), cap, cost)
    backward = _Edge(source, len(graph[source]), 0, -cost)
    graph[source].append(forward)
    graph[target].append(backward)
    return forward


def _min_cost_flow(graph: List[List[_Edge]], source: int, sink: int, required: int) -> int:
    flow = 0
    node_count = len(graph)
    while flow < required:
        dist = [float("inf")] * node_count
        in_queue = [False] * node_count
        previous_node = [-1] * node_count
        previous_edge = [-1] * node_count
        dist[source] = 0
        queue = [source]
        in_queue[source] = True
        while queue:
            current = queue.pop(0)
            in_queue[current] = False
            for edge_index, edge in enumerate(graph[current]):
                if edge.cap <= 0:
                    continue
                candidate = dist[current] + edge.cost
                if candidate < dist[edge.to]:
                    dist[edge.to] = candidate
                    previous_node[edge.to] = current
                    previous_edge[edge.to] = edge_index
                    if not in_queue[edge.to]:
                        queue.append(edge.to)
                        in_queue[edge.to] = True
        if dist[sink] == float("inf"):
            break
        add = required - flow
        node = sink
        while node != source:
            parent = previous_node[node]
            edge = graph[parent][previous_edge[node]]
            add = min(add, edge.cap)
            node = parent
        node = sink
        while node != source:
            parent = previous_node[node]
            edge = graph[parent][previous_edge[node]]
            edge.cap -= add
            graph[node][edge.rev].cap += add
            node = parent
        flow += add
    return flow


def _validate_referee_assignments(
    matches: Sequence[Dict[str, Any]],
    assignments: Dict[str, List[str]],
    teams: Dict[str, TeamRef],
) -> None:
    team_schedule: Dict[str, List[Dict[str, Any]]] = defaultdict(list)
    for match in matches:
        for key in ("teamA", "teamB"):
            team_schedule[match[key]["id"]].append(match)

    occupied_slots: set[Tuple[str, str, str, str]] = set()
    for match in matches:
        referee_ids = assignments.get(match["id"], [])
        if len(referee_ids) != 2 or len(set(referee_ids)) != 2:
            raise EngineError("每场比赛必须安排两名不同的义务裁判，请重新安排")
        for referee_id in referee_ids:
            referee_team = teams.get(referee_id)
            if not referee_team:
                raise EngineError("义务裁判不属于当前项目队伍，请重新安排义务裁判")
            if referee_id in (match["teamA"]["id"], match["teamB"]["id"]):
                raise EngineError("义务裁判不能执裁本队比赛，请重新安排")

            slot_key = (referee_id, str(match["date"]), str(match["start"]), str(match["end"]))
            if slot_key in occupied_slots:
                raise EngineError("同一义务裁判在同一时段被安排了多场比赛，请重新安排")
            occupied_slots.add(slot_key)

            day_matches = [
                item for item in team_schedule.get(referee_id, [])
                if item["date"] == match["date"]
            ]
            if not day_matches:
                if match["zoneId"] != referee_team.zone_id:
                    raise EngineError("义务裁判当天没有本队比赛，却被安排到本队赛区之外，请重新安排")
                continue
            if any(item["zoneId"] != match["zoneId"] for item in day_matches):
                raise EngineError("义务裁判当天跨赛区执裁，请重新安排")

            target_start = _minutes(match["start"])
            target_end = _minutes(match["end"])
            for item in day_matches:
                if item["sessionId"] == match["sessionId"]:
                    raise EngineError("义务裁判在本队比赛时段被安排了执裁，请重新安排")
                item_start = _minutes(item["start"])
                item_end = _minutes(item["end"])
                if item_start < target_end and target_start < item_end:
                    raise EngineError("义务裁判执裁时间与本队比赛冲突，请重新安排")


def assign_referees(project: Dict[str, Any], schedule: Dict[str, Any]) -> Dict[str, Any]:
    matches = schedule.get("matches", [])
    if not matches:
        raise EngineError("还没有可安排裁判的比赛，请先生成赛程")
    teams = _team_map(project)
    if not teams:
        raise EngineError("还没有添加队伍，无法生成义务裁判")
    team_schedule: Dict[str, List[Dict[str, Any]]] = defaultdict(list)
    for match in matches:
        for key in ("teamA", "teamB"):
            team_id = match[key]["id"]
            team_schedule[team_id].append(match)

    referees = list(teams.values())
    required = len(matches) * 2
    source = 0
    match_offset = 1
    referee_offset = match_offset + len(matches)
    sink = referee_offset + len(referees)
    graph: List[List[_Edge]] = [[] for _ in range(sink + 1)]
    match_nodes: Dict[str, int] = {}
    referee_nodes: Dict[str, int] = {}
    referee_slot_nodes: Dict[Tuple[str, str, str, str], int] = {}

    for index, match in enumerate(matches):
        node = match_offset + index
        match_nodes[match["id"]] = node
        _add_edge(graph, source, node, 2, 0)
    for index, referee in enumerate(referees):
        node = referee_offset + index
        referee_nodes[referee.id] = node
        for load in range(required):
            _add_edge(graph, node, sink, 1, load)

    eligible_count = 0
    pair_edges: Dict[Tuple[str, str], _Edge] = {}
    for match in matches:
        for referee in referees:
            if _referee_eligibility(match, referee, team_schedule):
                eligible_count += 1
                slot_key = (referee.id, str(match["date"]), str(match["start"]), str(match["end"]))
                slot_node = referee_slot_nodes.get(slot_key)
                if slot_node is None:
                    slot_node = len(graph)
                    graph.append([])
                    referee_slot_nodes[slot_key] = slot_node
                    # One referee can officiate at most one match in the same session.
                    _add_edge(graph, slot_node, referee_nodes[referee.id], 1, 0)
                edge = _add_edge(graph, match_nodes[match["id"]], slot_node, 1, 0)
                pair_edges[(match["id"], referee.id)] = edge

    flow = _min_cost_flow(graph, source, sink, required)
    if flow < required:
        raise EngineError(
            "义务裁判无法满足每场两名的要求",
            {
                "requiredAssignments": required,
                "assignedAssignments": flow,
                "hint": "请检查赛区队伍数量、同一名义务裁判同一天只能在一个赛区执裁，以及同一时段每名义务裁判只能执裁一场的限制",
            },
        )

    assignments: Dict[str, List[str]] = {match["id"]: [] for match in matches}
    for (match_id, referee_id), edge in pair_edges.items():
        if edge.original - edge.cap > 0:
            assignments[match_id].append(referee_id)
    for referee_ids in assignments.values():
        if len(referee_ids) != 2:
            raise EngineError("裁判分配结果不完整，请重新安排")
    _validate_referee_assignments(matches, assignments, teams)

    load_map: Counter[str] = Counter()
    for referee_ids in assignments.values():
        for referee_id in referee_ids:
            load_map[referee_id] += 1

    referee_assignments: List[Dict[str, Any]] = []
    for match in matches:
        ids = assignments[match["id"]]
        referee_assignments.append(
            {
                "matchId": match["id"],
                "teamA": match["teamA"]["name"],
                "teamB": match["teamB"]["name"],
                "date": match["date"],
                "dateLabel": match["dateLabel"],
                "sessionId": match["sessionId"],
                "start": match["start"],
                "end": match["end"],
                "zoneId": match["zoneId"],
                "zoneName": match["zoneName"],
                "venueName": match["venueName"],
                "refereeTeamIds": ids,
                "refereeNames": [referee_display_name(teams[referee_id]) for referee_id in ids],
            }
        )
    loads = [
        {
            "teamId": referee.id,
            "teamName": referee_display_name(referee),
            "zoneId": referee.zone_id,
            "zoneName": referee.zone_name,
            "gender": referee.gender,
            "genderLabel": GENDER_LABELS[referee.gender],
            "count": load_map.get(referee.id, 0),
        }
        for referee in sorted(referees, key=lambda item: (item.zone_name, item.name))
    ]
    counts = [load["count"] for load in loads]
    fairness = {
        "min": min(counts) if counts else 0,
        "max": max(counts) if counts else 0,
        "totalAssignments": required,
        "refereeCount": len(referees),
        "equal": bool(counts) and max(counts) - min(counts) <= 1,
        "exact": bool(counts) and len(set(counts)) == 1,
    }
    warnings: List[str] = []
    if counts and not fairness["equal"]:
        warnings.append("受队伍当天赛区与时段限制，义务裁判场次无法完全均衡。")
    return {
        "createdAt": datetime.now().isoformat(timespec="seconds"),
        "ruleVersion": REFEREE_RULE_VERSION,
        "assignments": referee_assignments,
        "loads": loads,
        "fairness": fairness,
        "eligiblePairs": eligible_count,
        "warnings": warnings,
    }


def validate_export_ready(project: Dict[str, Any]) -> None:
    if not project.get("draw"):
        raise EngineError("请先完成抽签")
    schedule = project.get("schedule")
    if not schedule:
        raise EngineError("请先生成赛程")
    referees = project.get("referees")
    if not referees:
        raise EngineError("请先完成义务裁判安排")
    try:
        version = int(referees.get("ruleVersion") or 0)
    except (TypeError, ValueError):
        version = 0
    if version != REFEREE_RULE_VERSION:
        raise EngineError("义务裁判规则已更新，请重新安排义务裁判")
    if not schedule.get("matches"):
        raise EngineError("赛程为空，无法导出")
    known_match_ids = {match["id"] for match in schedule["matches"]}
    assignments: Dict[str, List[str]] = defaultdict(list)
    for assignment in referees.get("assignments") or []:
        match_id = str(assignment.get("matchId") or "")
        if match_id not in known_match_ids:
            raise EngineError("义务裁判安排包含已失效的比赛，请重新安排义务裁判")
        for referee_id in assignment.get("refereeTeamIds") or []:
            assignments[match_id].append(str(referee_id))
    _validate_referee_assignments(schedule["matches"], assignments, _team_map(project))


def summarize(project: Dict[str, Any]) -> Dict[str, Any]:
    teams = _team_map(project)
    schedule = project.get("schedule") or {}
    return {
        "zones": len(project.get("zones", [])),
        "dates": len(project.get("dates", [])),
        "teams": len(teams),
        "menTeams": sum(1 for team in teams.values() if team.gender == "men"),
        "womenTeams": sum(1 for team in teams.values() if team.gender == "women"),
        "matches": len(schedule.get("matches", [])),
    }
