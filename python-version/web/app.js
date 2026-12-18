const STORAGE_KEY = 'tournament-scheduler-v1';
const REFEREE_RULE_VERSION = 2;
const DEFAULT_FIRST = { name: '第一场', start: '19:00', end: '20:30' };
const DEFAULT_SECOND = { name: '第二场', start: '20:30', end: '22:00' };
const WEEKDAY_LABELS = ['周日', '周一', '周二', '周三', '周四', '周五', '周六'];
const GENDERS = [
  { key: 'men', label: '男子组', short: '男' },
  { key: 'women', label: '女子组', short: '女' },
];

const state = {
  project: null,
  view: 'setup',
  filters: { date: 'all', gender: 'all', zone: 'all', refereeZone: 'all' },
};

const NAV_ITEMS = [
  { id: 'setup', label: '基础设置', kicker: 'PROJECT SETUP', title: '赛区与比赛时间', icon: 'sliders' },
  { id: 'draw', label: '抽签分组', kicker: 'DRAW & GROUPS', title: '种子均衡抽签', icon: 'shuffle' },
  { id: 'schedule', label: '赛程安排', kicker: 'MATCH SCHEDULING', title: '50 套方案评分', icon: 'calendar' },
  { id: 'referees', label: '义务裁判', kicker: 'REFEREE ROTATION', title: '裁判负荷均衡', icon: 'flag' },
  { id: 'export', label: '导出表格', kicker: 'EXCEL EXPORT', title: '导出赛事总表', icon: 'download' },
];

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));

function esc(value) {
  return String(value ?? '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#039;');
}

function uid(prefix = 'id') {
  if (window.crypto?.randomUUID) return `${prefix}-${crypto.randomUUID()}`;
  return `${prefix}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 9)}`;
}

function icon(name) {
  const paths = {
    sliders: '<path d="M4 6h12M4 14h12M7 4v4M14 12v4"/>',
    shuffle: '<path d="M4 6h2c4 0 4 8 8 8h2M13 11l3 3-3 3M4 14h2c2 0 3-2 4-4M13 3l3 3-3 3M14 6h2"/>',
    calendar: '<rect x="3" y="5" width="14" height="12" rx="2"/><path d="M3 9h14M7 3v4M13 3v4M7 12h2M11 12h2"/>',
    flag: '<path d="M5 17V4M5 5h10l-2 3 2 3H5"/>',
    download: '<path d="M10 3v10M6 10l4 4 4-4M4 17h12"/>',
    plus: '<path d="M10 4v12M4 10h12"/>',
    trash: '<path d="M4 6h12M8 6V4h4v2M6 6l1 11h6l1-11"/>',
    pencil: '<path d="M4 14v3h3L16 8l-3-3L4 14zM11 7l3 3"/>',
    arrow: '<path d="M4 10h11M11 6l4 4-4 4"/>',
    check: '<path d="M4 10l4 4 8-9"/>',
    lock: '<rect x="5" y="9" width="10" height="8" rx="2"/><path d="M7 9V7a3 3 0 0 1 6 0v2"/>',
    users: '<circle cx="7" cy="7" r="3"/><path d="M2.5 16c.6-3 2.2-4.5 4.5-4.5s3.9 1.5 4.5 4.5M13 5.5a2.5 2.5 0 0 1 0 5M13 12c2.1.2 3.4 1.5 4 4"/>',
    pin: '<path d="M10 18s5-5.2 5-10a5 5 0 1 0-10 0c0 4.8 5 10 5 10z"/><circle cx="10" cy="8" r="1.8"/>',
    clock: '<circle cx="10" cy="10" r="7"/><path d="M10 6v5l3 2"/>',
    trophy: '<path d="M6 4h8v4a4 4 0 0 1-8 0V4zM7 16h6M10 12v4M6 6H3v2a3 3 0 0 0 3 3M14 6h3v2a3 3 0 0 1-3 3"/>',
    spark: '<path d="M10 2l1.4 5.1L16 10l-4.6 2.9L10 18l-1.4-5.1L4 10l4.6-2.9L10 2z"/>',
  };
  return `<svg viewBox="0 0 20 20" aria-hidden="true">${paths[name] || paths.spark}</svg>`;
}

function navIcon(name) {
  return `<span class="nav-icon">${icon(name)}</span>`;
}

function dateLabelFromISO(value) {
  if (!value) return '';
  const parts = String(value).split('-');
  if (parts.length !== 3) return String(value);
  return `${Number(parts[1])}月${Number(parts[2])}日`;
}

function dateBadge(value) {
  if (!value) return { day: '--', month: '--' };
  const parts = String(value).split('-');
  return { day: parts[2] ? String(Number(parts[2])) : '--', month: parts[1] ? `${Number(parts[1])}月` : '--' };
}

function futureISO(days = 7) {
  const value = new Date();
  value.setDate(value.getDate() + days);
  return `${value.getFullYear()}-${String(value.getMonth() + 1).padStart(2, '0')}-${String(value.getDate()).padStart(2, '0')}`;
}

function todayISO() {
  return futureISO(0);
}

function nextFridayISO(offsetDays = 0) {
  const today = todayISO();
  const delta = ((5 - weekdayIndex(today)) + 7) % 7;
  return addDaysISO(today, delta + offsetDays);
}

function parseISODate(value) {
  const [year, month, day] = String(value).split('-').map(Number);
  return new Date(Date.UTC(year, month - 1, day));
}

function formatISODate(value) {
  return `${value.getUTCFullYear()}-${String(value.getUTCMonth() + 1).padStart(2, '0')}-${String(value.getUTCDate()).padStart(2, '0')}`;
}

function addDaysISO(value, days) {
  const dateValue = parseISODate(value);
  dateValue.setUTCDate(dateValue.getUTCDate() + days);
  return formatISODate(dateValue);
}

function weekdayIndex(value) {
  return parseISODate(value).getUTCDay();
}

function weekdayLabel(value) {
  if (!value) return '';
  return WEEKDAY_LABELS[weekdayIndex(value)] || '';
}

function isFridayISO(value) {
  return Boolean(value) && weekdayIndex(value) === 5;
}

const BATCH_SKIP_MODES = [
  { value: 'none', title: '每天都添加', hint: '范围内的每一天都会生成比赛日。' },
  { value: 'weekend', title: '跳过周六、周日', hint: '只添加周一至周五的比赛日。' },
  { value: 'mon-thu', title: '跳过周一至周四', hint: '只保留周五、周六、周日，适合只在周末集中比赛。' },
];

function planBatchDates(start, end, skipMode, existing) {
  const plan = { days: [], existing: 0, weekend: 0, weekday: 0, fridays: 0, overflow: false };
  if (!start || !end || start > end) return plan;
  let cursor = start;
  let loops = 0;
  while (cursor <= end && loops < 400) {
    const day = weekdayIndex(cursor);
    const isWeekend = day === 0 || day === 6;
    const isMonToThu = day >= 1 && day <= 4;
    if (existing.has(cursor)) {
      plan.existing += 1;
    } else if (skipMode === 'weekend' && isWeekend) {
      plan.weekend += 1;
    } else if (skipMode === 'mon-thu' && isMonToThu) {
      plan.weekday += 1;
    } else {
      plan.days.push(cursor);
      if (day === 5) plan.fridays += 1;
    }
    cursor = addDaysISO(cursor, 1);
    loops += 1;
  }
  plan.overflow = loops >= 400;
  return plan;
}

function timeToMinutes(value) {
  const [hour, minute] = String(value).split(':').map(Number);
  return hour * 60 + minute;
}

function minutesToTime(minutes) {
  const safe = Math.max(0, Math.min(23 * 60 + 59, Math.round(minutes)));
  return `${String(Math.floor(safe / 60)).padStart(2, '0')}:${String(safe % 60).padStart(2, '0')}`;
}

function makeSessions() {
  return [
    { id: uid('session'), ...DEFAULT_FIRST },
    { id: uid('session'), ...DEFAULT_SECOND },
  ];
}

function newProject(name) {
  return {
    id: uid('project'),
    name: String(name || '未命名赛事').trim() || '未命名赛事',
    createdAt: new Date().toISOString(),
    dates: [],
    zones: [],
    draw: null,
    schedule: null,
    referees: null,
  };
}

function clone(value) {
  return JSON.parse(JSON.stringify(value));
}

function resetFilters() {
  state.filters = { date: 'all', gender: 'all', zone: 'all', refereeZone: 'all' };
}

function saveProject() {
  if (!state.project) return;
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ project: state.project, savedAt: new Date().toISOString() }));
    const badge = $('#save-badge');
    if (badge) {
      badge.classList.remove('saving');
      badge.innerHTML = '<i></i> 已自动保存';
    }
  } catch (error) {
    console.error(error);
    toast('浏览器本地存储空间不足，当前修改可能无法长期保存。', 'error');
  }
}

function loadProject() {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const data = JSON.parse(raw);
    const project = data?.project || null;
    const scheduleInvalidated = invalidateStaleScheduleScore(project);
    const refereesInvalidated = invalidateStaleRefereeRules(project);
    return { project: normalizeRefereeNames(project), refereesInvalidated, scheduleInvalidated };
  } catch {
    return null;
  }
}

function refereeDisplayName(team) {
  const gender = GENDERS.find((item) => item.key === team?.gender);
  return gender ? `${team.name}（${gender.short}）` : String(team?.name || '');
}

function hasCurrentScheduleScore(schedule) {
  const details = schedule?.scoreDetails;
  return Boolean(details && Array.isArray(details.events) && details.rule);
}

function invalidateStaleScheduleScore(project) {
  if (!project?.schedule) return false;
  if (hasCurrentScheduleScore(project.schedule)) return false;
  project.schedule = null;
  project.referees = null;
  return true;
}

function invalidateStaleRefereeRules(project) {
  if (!project?.referees) return false;
  const version = Number(project.referees.ruleVersion || 0);
  if (version === REFEREE_RULE_VERSION) return false;
  project.referees = null;
  return true;
}

function hasCurrentRefereeResult(project) {
  return Boolean(project?.referees)
    && Number(project.referees.ruleVersion || 0) === REFEREE_RULE_VERSION;
}

function normalizeRefereeNames(project) {
  if (!project) return project;
  invalidateStaleRefereeRules(project);
  if (!project.referees) return project;
  const teamNames = {};
  for (const zone of project.zones || []) {
    for (const gender of GENDERS) {
      for (const team of zone.teams?.[gender.key] || []) {
        teamNames[team.id] = refereeDisplayName({ ...team, gender: gender.key });
      }
    }
  }
  for (const assignment of project.referees.assignments || []) {
    if (Array.isArray(assignment.refereeTeamIds)) {
      assignment.refereeNames = assignment.refereeTeamIds.map((id, index) => (
        teamNames[id] || assignment.refereeNames?.[index] || '未知队伍'
      ));
    }
  }
  for (const load of project.referees.loads || []) {
    if (teamNames[load.teamId]) load.teamName = teamNames[load.teamId];
  }
  return project;
}

function projectStageView(project) {
  return hasCurrentRefereeResult(project) ? 'export' : project?.schedule ? 'referees' : project?.draw ? 'schedule' : 'setup';
}

function safeFileStem(value) {
  return String(value || '赛事项目')
    .replace(/[\\/:*?"<>|]+/g, '-')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, 60) || '赛事项目';
}

function saveProjectFile() {
  if (!state.project) {
    toast('当前没有可保存的项目。', 'error');
    return;
  }
  const payload = {
    format: 'tournament-scheduler-project',
    version: 1,
    savedAt: new Date().toISOString(),
    project: state.project,
  };
  const blob = new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = `${safeFileStem(state.project.name)}_赛事项目.json`;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1500);
  toast('项目文件已保存，可用于备份或迁移。');
}

function normalizeImportedProject(raw) {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
    throw new Error('项目文件格式不正确。');
  }
  if (!Array.isArray(raw.zones) || !Array.isArray(raw.dates)) {
    throw new Error('项目文件缺少赛区或比赛时间数据。');
  }
  const project = raw;
  project.id ||= uid('project');
  project.name = String(project.name || '导入项目').trim() || '导入项目';
  project.createdAt ||= new Date().toISOString();
  project.draw ??= null;
  project.schedule ??= null;
  project.referees ??= null;
  const scheduleInvalidated = invalidateStaleScheduleScore(project);
  const refereesInvalidated = invalidateStaleRefereeRules(project);

  for (const zone of project.zones) {
    if (!zone || typeof zone !== 'object') throw new Error('赛区数据格式不正确。');
    zone.id ||= uid('zone');
    zone.name = String(zone.name || '未命名赛区').trim() || '未命名赛区';
    zone.teams ||= {};
    zone.venues ||= {};
    for (const gender of GENDERS) {
      zone.teams[gender.key] = Array.isArray(zone.teams[gender.key]) ? zone.teams[gender.key] : [];
      zone.venues[gender.key] = Array.isArray(zone.venues[gender.key]) ? zone.venues[gender.key] : [];
      for (const team of zone.teams[gender.key]) {
        team.id ||= uid('team');
        team.name = String(team.name || '未命名队伍').trim() || '未命名队伍';
        team.seed = Boolean(team.seed);
      }
      for (const venue of zone.venues[gender.key]) {
        venue.id ||= uid('venue');
        venue.name = String(venue.name || '未命名场地').trim() || '未命名场地';
      }
    }
  }

  for (const day of project.dates) {
    if (!day || typeof day !== 'object') throw new Error('比赛日期数据格式不正确。');
    day.id ||= uid('date');
    if (!day.date) throw new Error('比赛日期缺少具体日期。');
    day.label = dateLabelFromISO(day.date);
    day.sessions = Array.isArray(day.sessions) ? day.sessions : [];
    for (const session of day.sessions) {
      session.id ||= uid('session');
      session.name = String(session.name || '场次').trim() || '场次';
      if (!session.start || !session.end) throw new Error(`“${day.label}”存在缺少时间的场次。`);
    }
  }
  normalizeRefereeNames(project);
  return { project, refereesInvalidated, scheduleInvalidated };
}

async function importProjectFile(file) {
  if (!file) return;
  if (file.size > 12 * 1024 * 1024) {
    toast('项目文件过大，无法载入。', 'error');
    return;
  }
  try {
    const payload = JSON.parse(await file.text());
    const normalized = normalizeImportedProject(payload?.project || payload);
    const project = normalized.project;
    if (state.project) {
      const ok = await confirmDialog({
        title: '载入项目文件',
        message: '当前浏览器中的项目会被载入的项目替换。请确认当前修改已经保存为项目文件。',
        confirmText: '载入并替换',
        danger: true,
      });
      if (!ok) return;
    }
    state.project = project;
    state.view = projectStageView(project);
    resetFilters();
    saveProject();
    showWorkspace();
    toast(`项目“${project.name}”已载入，并保存到当前浏览器。`);
    if (normalized.scheduleInvalidated) {
      toast('旧版评分口径已更新，原赛程与义务裁判已清除，请重新生成。', 'error');
    }
    if (normalized.refereesInvalidated) {
      toast('旧版义务裁判安排已失效，请按新规则重新安排。', 'error');
    }
  } catch (error) {
    toast(`项目文件载入失败：${error.message || '文件内容无法识别'}`, 'error');
  }
}

function showWorkspace() {
  $('#welcome').classList.add('hidden');
  $('#workspace').classList.remove('hidden');
  $('#sidebar-project-name').textContent = state.project?.name || '未命名项目';
  render();
}

function showWelcome() {
  $('#workspace').classList.add('hidden');
  $('#welcome').classList.remove('hidden');
  closeModal();
}

function teamCount(project, gender) {
  return project.zones.reduce((total, zone) => total + (zone.teams?.[gender] || []).length, 0);
}

function baseIssues(project = state.project) {
  const issues = [];
  if (!project.zones.length) issues.push('至少创建 1 个赛区');
  if (!project.dates.length) issues.push('至少添加 1 个比赛日期');
  for (const gender of GENDERS) {
    const count = teamCount(project, gender.key);
    if (count < 2) issues.push(`${gender.label}至少需要 2 支队伍（当前 ${count} 支）`);
  }
  for (const zone of project.zones) {
    for (const gender of GENDERS) {
      const hasTeams = (zone.teams?.[gender.key] || []).length > 0;
      const hasVenue = (zone.venues?.[gender.key] || []).length > 0;
      if (hasTeams && !hasVenue) issues.push(`${zone.name}缺少${gender.label}场地`);
    }
  }
  return issues;
}

function hasBaseData(project = state.project) {
  return Boolean(project?.zones?.length && project?.dates?.length);
}

function invalidateDraw() {
  if (!state.project) return;
  state.project.draw = null;
  state.project.schedule = null;
  state.project.referees = null;
}

function invalidateSchedule() {
  if (!state.project) return;
  state.project.schedule = null;
  state.project.referees = null;
}

function go(view) {
  if (!state.project) return;
  state.view = view;
  render();
  window.scrollTo({ top: 0, behavior: 'smooth' });
}

function render() {
  if (!state.project) return;
  $('#sidebar-project-name').textContent = state.project.name;
  renderNav();
  const item = NAV_ITEMS.find((entry) => entry.id === state.view) || NAV_ITEMS[0];
  $('#topbar-kicker').textContent = item.kicker;
  $('#topbar-title').textContent = item.title;
  const views = {
    setup: renderSetup,
    draw: renderDraw,
    schedule: renderSchedule,
    referees: renderReferees,
    export: renderExport,
  };
  $('#content').innerHTML = (views[state.view] || renderSetup)();
}

function renderNav() {
  const p = state.project;
  const done = {
    setup: hasBaseData(p),
    draw: Boolean(p.draw),
    schedule: Boolean(p.schedule),
    referees: hasCurrentRefereeResult(p),
    export: hasCurrentRefereeResult(p),
  };
  $('#side-nav').innerHTML = NAV_ITEMS.map((item) => `
    <button class="nav-item ${state.view === item.id ? 'active' : ''} ${done[item.id] ? 'done' : ''}" data-action="nav" data-view="${item.id}">
      ${navIcon(item.icon)}
      <span>${item.label}</span>
      <span class="nav-check">${done[item.id] ? '✓' : ''}</span>
    </button>
  `).join('');
  const completed = Object.values(done).filter(Boolean).length;
  const meter = $('#step-meter-fill');
  const label = $('#step-meter-label');
  if (meter) meter.style.width = `${Math.round((completed / 5) * 100)}%`;
  if (label) label.textContent = `${completed} / 5`;
}

function toast(message, kind = 'success') {
  const root = $('#toast-root');
  const element = document.createElement('div');
  element.className = `toast ${kind}`;
  element.textContent = message;
  root.appendChild(element);
  setTimeout(() => {
    element.style.opacity = '0';
    element.style.transform = 'translateY(8px)';
    element.style.transition = 'opacity .2s, transform .2s';
    setTimeout(() => element.remove(), 220);
  }, 3400);
}

let modalDismissHandler = null;

function openModal(html, options = {}) {
  const root = $('#modal-root');
  modalDismissHandler = typeof options.onDismiss === 'function' ? options.onDismiss : null;
  root.innerHTML = `<div class="modal-backdrop" data-modal-backdrop>
    <div class="modal ${options.wide ? 'wide' : ''} ${options.narrow ? 'narrow' : ''}" role="dialog" aria-modal="true">
      ${html}
    </div>
  </div>`;
  document.body.style.overflow = 'hidden';
  setTimeout(() => {
    const focusTarget = root.querySelector('[autofocus], input, select, textarea, button');
    focusTarget?.focus();
  }, 40);
}

function closeModal(dismiss = false) {
  const handler = modalDismissHandler;
  modalDismissHandler = null;
  $('#modal-root').innerHTML = '';
  document.body.style.overflow = '';
  if (dismiss && handler) handler();
}

function showLoading(title = '正在计算方案', text = '请稍候，编排器正在搜索可行赛程…') {
  $('#loading-title').textContent = title;
  $('#loading-text').textContent = text;
  $('#loading-root').classList.remove('hidden');
}

function hideLoading() {
  $('#loading-root').classList.add('hidden');
}

async function api(path, payload) {
  const response = await fetch(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  let data;
  try {
    data = await response.json();
  } catch {
    throw new Error('服务器返回了无法解析的内容');
  }
  if (!response.ok || data.ok === false) {
    const error = new Error(data.error || '操作失败');
    error.details = data.details || {};
    throw error;
  }
  return data;
}

function showFailureModal(title, error) {
  const details = error.details || {};
  const hint = details.hint || '';
  const extra = Object.entries(details)
    .filter(([key]) => key !== 'hint')
    .map(([key, value]) => `<span class="badge">${esc(key)}：${esc(value)}</span>`)
    .join(' ');
  openModal(`
    <div class="modal-head">
      <div>
        <h3>${esc(title)}</h3>
        <p>当前条件下没有找到可用的完整安排。</p>
      </div>
      <button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>
    </div>
    <div class="modal-body">
      <div class="warning-box"><b>${esc(error.message || '生成失败')}</b>${hint ? `<br>${esc(hint)}` : ''}</div>
      ${extra ? `<div class="zone-balance" style="margin-top:14px">${extra}</div>` : ''}
      <div class="rule-list">
        <div class="rule"><i>1</i><span>检查每个有队伍的赛区，是否都配置了对应性别的场地。</span></div>
        <div class="rule"><i>2</i><span>如果赛程较紧，可增加比赛日期、场次或场地，或允许一天多赛。</span></div>
        <div class="rule"><i>3</i><span>如果裁判无法安排，确认赛区内有足够多且当天不冲突的队伍。</span></div>
      </div>
    </div>
    <div class="modal-foot"><button class="btn btn-primary" data-action="close-modal">我知道了</button></div>
  `);
}

function confirmDialog({ title, message, confirmText = '确认', danger = false }) {
  return new Promise((resolve) => {
    openModal(`
      <div class="modal-head">
        <div><h3>${esc(title)}</h3><p>${esc(message)}</p></div>
        <button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>
      </div>
      <div class="modal-foot">
        <button class="btn btn-ghost" data-action="close-modal">取消</button>
        <button class="btn ${danger ? 'btn-danger' : 'btn-primary'}" id="confirm-ok">${esc(confirmText)}</button>
      </div>
    `, { narrow: true, onDismiss: () => resolve(false) });
    $('#confirm-ok').addEventListener('click', () => {
      modalDismissHandler = null;
      closeModal();
      resolve(true);
    });
  });
}

function openSetupModal() {
  const defaultDate = futureISO(7);
  openModal(`
    <div class="modal-head">
      <div>
        <h3>添加第一个赛区与比赛时间</h3>
        <p>项目已创建。先定义赛区和日期，进入项目后还可以继续添加。</p>
      </div>
      <button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>
    </div>
    <div class="modal-body">
      <div class="form-grid">
        <div>
          <label class="field-label" for="setup-zone-name">首个赛区名称</label>
          <input id="setup-zone-name" class="input" value="赛区1" maxlength="30" autofocus>
        </div>
        <div>
          <label class="field-label" for="setup-date">首个比赛日期</label>
          <input id="setup-date" class="input" type="date" value="${defaultDate}">
        </div>
      </div>
      <div class="card card-soft" style="margin-top:18px">
        <div class="card-body">
          <div class="section-title" style="margin-bottom:10px"><h4>默认场次</h4><span class="badge teal">自动创建</span></div>
          <div class="zone-balance">
            <span class="chip">第一场 · 19:00-20:30</span>
            <span class="chip">第二场 · 20:30-22:00</span>
          </div>
          <p class="field-hint">日期创建后，可在“基础设置”中修改场次名称和时间。</p>
        </div>
      </div>
    </div>
    <div class="modal-foot">
      <button class="btn btn-ghost" data-action="skip-setup">稍后设置</button>
      <button class="btn btn-primary" id="setup-save">保存并进入项目</button>
    </div>
  `);
  const save = () => {
    const zoneName = $('#setup-zone-name').value.trim() || '赛区1';
    const dateValue = $('#setup-date').value || defaultDate;
    state.project.zones.push({
      id: uid('zone'),
      name: zoneName,
      teams: { men: [], women: [] },
      venues: { men: [], women: [] },
    });
    state.project.dates.push({
      id: uid('date'),
      date: dateValue,
      label: dateLabelFromISO(dateValue),
      sessions: makeSessions(),
    });
    saveProject();
    closeModal();
    go('setup');
    toast('赛区与默认场次已添加，可继续录入队伍和场地。');
  };
  $('#setup-save').addEventListener('click', save);
}

function buildDemoProject() {
  const project = newProject('示例 · 城市羽毛球联赛');
  const names = {
    z1: {
      men: ['云岚队', '赤羽队', '长风队'],
      women: ['星火队', '青禾队', '月影队'],
    },
    z2: {
      men: ['山海队', '疾风队', '破浪队'],
      women: ['花间队', '朝露队', '霜华队'],
    },
  };
  // 示例日期包含周五，用来体现“周五跨赛区”计分与算法避开策略
  const demoOffsets = [0, 1, 2, 4, 7];
  for (const offset of demoOffsets) {
    const iso = addDaysISO(nextFridayISO(), offset);
    project.dates.push({
      id: uid('date'),
      date: iso,
      label: dateLabelFromISO(iso),
      sessions: makeSessions(),
    });
  }
  for (const zoneKey of ['z1', 'z2']) {
    const zoneIndex = zoneKey === 'z1' ? 1 : 2;
    const zone = {
      id: uid('zone'),
      name: `赛区${zoneIndex}`,
      teams: { men: [], women: [] },
      venues: {
        men: [
          { id: uid('venue'), name: `男子场地${zoneIndex}-1` },
          { id: uid('venue'), name: `男子场地${zoneIndex}-2` },
        ],
        women: [
          { id: uid('venue'), name: `女子场地${zoneIndex}-1` },
          { id: uid('venue'), name: `女子场地${zoneIndex}-2` },
        ],
      },
    };
    for (const gender of GENDERS) {
      names[zoneKey][gender.key].forEach((name, index) => {
        zone.teams[gender.key].push({
          id: uid('team'),
          name,
          seed: index === 0,
        });
      });
    }
    project.zones.push(zone);
  }
  return project;
}

function init() {
  const loaded = loadProject();
  if (loaded?.project) {
    state.project = loaded.project;
    resetFilters();
    state.view = projectStageView(loaded.project);
    showWorkspace();
    if (loaded.scheduleInvalidated) {
      saveProject();
      toast('评分口径已更新，旧赛程与义务裁判已清除，请重新生成。', 'error');
    }
    if (loaded.refereesInvalidated) {
      saveProject();
      toast('义务裁判规则已更新，旧安排已清除，请重新安排。', 'error');
    }
  } else {
    showWelcome();
  }

  $('#create-project-form').addEventListener('submit', (event) => {
    event.preventDefault();
    const name = $('#project-name').value.trim();
    if (!name) return;
    state.project = newProject(name);
    saveProject();
    showWorkspace();
    state.view = 'setup';
    render();
    openSetupModal();
  });

  $('#load-demo-button').addEventListener('click', () => {
    resetFilters();
    state.project = buildDemoProject();
    saveProject();
    showWorkspace();
    state.view = 'setup';
    render();
    toast('示例项目已载入，可直接体验抽签与赛程安排。');
  });

  $('#save-project-file-button').addEventListener('click', saveProjectFile);
  $('#load-project-file-button').addEventListener('click', () => $('#project-file-input').click());
  $('#welcome-load-project-button').addEventListener('click', () => $('#project-file-input').click());
  $('#project-file-input').addEventListener('change', async (event) => {
    const file = event.target.files?.[0];
    event.target.value = '';
    await importProjectFile(file);
  });

  $('#new-project-button').addEventListener('click', async () => {
    const ok = await confirmDialog({
      title: '新建项目',
      message: '当前项目会从浏览器本地移除。建议先保存项目文件或导出需要的表格。',
      confirmText: '新建并清空',
      danger: true,
    });
    if (!ok) return;
    localStorage.removeItem(STORAGE_KEY);
    state.project = null;
    state.view = 'setup';
    resetFilters();
    showWelcome();
  });

  $('#rename-project-button').addEventListener('click', renameProject);

  document.addEventListener('click', handleClick);
  document.addEventListener('change', handleChange);
  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && $('#modal-root').innerHTML) closeModal(true);
  });
}


function renderSetup() {
  const p = state.project;
  const issues = baseIssues(p);
  const men = teamCount(p, 'men');
  const women = teamCount(p, 'women');
  return `
    <div class="page-head">
      <div>
        <p class="kicker">01 · 项目资料</p>
        <h3>先搭好比赛的基本骨架</h3>
        <p>按赛区录入男子组、女子组队伍和对应场地，再设置每天的比赛场次。所有后续抽签与赛程都会基于这里的数据。</p>
      </div>
      <div class="page-actions">
        <button class="btn btn-ghost" data-action="batch-add-date">${icon('calendar')} 批量添加时间</button>
        <button class="btn btn-ghost" data-action="add-date">${icon('plus')} 添加单日</button>
        <button class="btn btn-primary" data-action="add-zone">${icon('plus')} 添加赛区</button>
      </div>
    </div>

    <div class="stats">
      <div class="stat">
        <div class="stat-top"><span>比赛日期</span><span class="stat-icon">${icon('calendar')}</span></div>
        <strong>${p.dates.length}</strong><small>天 · 含 ${p.dates.reduce((sum, d) => sum + d.sessions.length, 0)} 个时段</small>
      </div>
      <div class="stat">
        <div class="stat-top"><span>赛区</span><span class="stat-icon">${icon('pin')}</span></div>
        <strong>${p.zones.length}</strong><small>个比赛区域</small>
      </div>
      <div class="stat">
        <div class="stat-top"><span>男子组队伍</span><span class="stat-icon">${icon('users')}</span></div>
        <strong>${men}</strong><small>支队伍</small>
      </div>
      <div class="stat">
        <div class="stat-top"><span>女子组队伍</span><span class="stat-icon">${icon('flag')}</span></div>
        <strong>${women}</strong><small>支队伍</small>
      </div>
    </div>

    ${issues.length ? `
      <div class="warning-box" style="margin-bottom:18px">
        <b>还有 ${issues.length} 项准备工作需要完成：</b>
        ${issues.slice(0, 4).map((issue) => `<div style="margin-top:5px">· ${esc(issue)}</div>`).join('')}
        ${issues.length > 4 ? `<div style="margin-top:5px">· 其余 ${issues.length - 4} 项请在下方补充</div>` : ''}
      </div>
    ` : `
      <div class="card card-soft" style="margin-bottom:18px">
        <div class="card-body" style="display:flex;align-items:center;gap:12px;color:var(--teal);font-size:13px;font-weight:700">
          <span class="stat-icon" style="background:var(--teal-soft);color:var(--teal)">${icon('check')}</span>
          基础资料已齐全，可以进入抽签分组。
          <button class="btn btn-sm btn-teal" style="margin-left:auto" data-action="nav" data-view="draw">开始抽签 ${icon('arrow')}</button>
        </div>
      </div>
    `}

    <div class="stack">
      <section class="card date-card">
        <div class="card-head">
          <div>
            <div class="section-title" style="margin-bottom:0"><h4>比赛时间</h4></div>
            <p class="small muted" style="margin:5px 0 0">每个日期可包含多个场次，默认第一场 19:00-20:30、第二场 20:30-22:00。</p>
          </div>
          <div class="zone-balance">
            <button class="btn btn-sm btn-ghost" data-action="batch-add-date">批量添加时间</button>
            <button class="btn btn-sm btn-ghost" data-action="add-date">${icon('plus')} 添加日期</button>
          </div>
        </div>
        <div class="sessions">
          ${p.dates.length ? p.dates.map(renderDateCard).join('') : `<div class="empty-inline">还没有比赛日期，点击右上角“添加日期”。</div>`}
        </div>
      </section>

      <section class="card">
        <div class="card-head">
          <div>
            <div class="section-title" style="margin-bottom:0"><h4>赛区、队伍与场地</h4></div>
            <p class="small muted" style="margin:5px 0 0">每个赛区按男子组、女子组分别录入队伍和义务裁判来源队伍。每个场地只服务一个性别组。</p>
          </div>
          <button class="btn btn-sm btn-primary" data-action="add-zone">${icon('plus')} 添加赛区</button>
        </div>
        <div class="stack" style="padding:18px">
          ${p.zones.length ? p.zones.map((zone, index) => renderZoneCard(zone, index)).join('') : `<div class="empty-inline">还没有赛区，点击右上角“添加赛区”。</div>`}
        </div>
      </section>
    </div>
  `;
}

function renderDateCard(item) {
  const badge = dateBadge(item.date);
  const weekday = weekdayLabel(item.date);
  const friday = isFridayISO(item.date);
  return `
    <div class="date-card" style="border:1px solid var(--line);border-radius:14px;overflow:hidden;margin-top:12px">
      <div class="date-head">
        <div class="date-badge"><b>${esc(badge.day)}</b><small>${esc(badge.month)}</small></div>
        <div class="date-head-info">
          <strong>${esc(item.label || dateLabelFromISO(item.date))}</strong>
          <span>${item.sessions.length} 个场次 · ${esc(weekday)}${friday ? '（跨赛区计分日）' : ''} · 日期可修改</span>
        </div>
        <input class="input input-inline" style="max-width:165px" type="date" value="${esc(item.date)}" data-edit="date-value" data-date="${esc(item.id)}">
        <button class="icon-button" data-action="delete-date" data-date="${esc(item.id)}" title="删除日期">${icon('trash')}</button>
      </div>
      <div class="sessions">
        ${item.sessions.map((session, index) => `
          <div class="session-row">
            <span class="session-index">${String(index + 1).padStart(2, '0')}</span>
            <input class="input session-name-input" value="${esc(session.name)}" maxlength="20" data-edit="session-name" data-date="${esc(item.id)}" data-session="${esc(session.id)}" aria-label="场次名称">
            <input class="input time-start" type="time" value="${esc(session.start)}" data-edit="session-start" data-date="${esc(item.id)}" data-session="${esc(session.id)}" aria-label="开始时间">
            <span class="time-sep">—</span>
            <input class="input time-end" type="time" value="${esc(session.end)}" data-edit="session-end" data-date="${esc(item.id)}" data-session="${esc(session.id)}" aria-label="结束时间">
            <button class="icon-button" data-action="delete-session" data-date="${esc(item.id)}" data-session="${esc(session.id)}" title="删除场次">${icon('trash')}</button>
          </div>
        `).join('')}
        <button class="btn btn-sm btn-ghost add-inline" data-action="add-session" data-date="${esc(item.id)}">${icon('plus')} 添加场次</button>
      </div>
    </div>
  `;
}

function renderZoneCard(zone, index) {
  return `
    <div class="card zone-card">
      <div class="zone-head">
        <span class="zone-index">Z${String(index + 1).padStart(2, '0')}</span>
        <input class="zone-name-input" value="${esc(zone.name)}" maxlength="30" data-edit="zone-name" data-zone="${esc(zone.id)}" aria-label="赛区名称">
        <span class="spacer"></span>
        <button class="btn btn-xs btn-danger" data-action="delete-zone" data-zone="${esc(zone.id)}">${icon('trash')} 删除赛区</button>
      </div>
      <div class="zone-body">
        ${GENDERS.map((gender) => renderGenderPanel(zone, gender)).join('')}
      </div>
    </div>
  `;
}

function renderGenderPanel(zone, gender) {
  const teams = zone.teams?.[gender.key] || [];
  const venues = zone.venues?.[gender.key] || [];
  const seeded = teams.filter((team) => team.seed).length;
  return `
    <div class="gender-panel ${gender.key === 'women' ? 'women' : ''}">
      <div class="gender-title">
        <b>${gender.label}</b>
        <span class="badge">${teams.length} 队 · ${venues.length} 场地 · ${seeded} 种子</span>
      </div>
      <div class="sub-block">
        <div class="sub-block-head">
          <span>队伍</span>
          <button class="text-button" data-action="add-team" data-zone="${esc(zone.id)}" data-gender="${gender.key}">+ 添加队伍</button>
        </div>
        <div class="chip-list">
          ${teams.length ? teams.map((team) => `
            <span class="chip">
              ${team.seed ? '<span class="star" title="拥有种子权">★</span>' : ''}
              <span>${esc(team.name)}</span>
              <button data-action="edit-team" data-zone="${esc(zone.id)}" data-gender="${gender.key}" data-team="${esc(team.id)}" title="编辑队伍" aria-label="编辑队伍">改</button>
              <button data-action="delete-team" data-zone="${esc(zone.id)}" data-gender="${gender.key}" data-team="${esc(team.id)}" title="删除队伍" aria-label="删除队伍">×</button>
            </span>
          `).join('') : '<span class="empty-inline">尚未添加队伍</span>'}
        </div>
      </div>
      <div class="sub-block">
        <div class="sub-block-head">
          <span>场地</span>
          <button class="text-button" data-action="add-venue" data-zone="${esc(zone.id)}" data-gender="${gender.key}">+ 添加场地</button>
        </div>
        <div class="chip-list">
          ${venues.length ? venues.map((venue) => `
            <span class="chip venue">
              <span>${esc(venue.name)}</span>
              <button data-action="edit-venue" data-zone="${esc(zone.id)}" data-gender="${gender.key}" data-venue="${esc(venue.id)}" title="编辑场地" aria-label="编辑场地">改</button>
              <button data-action="delete-venue" data-zone="${esc(zone.id)}" data-gender="${gender.key}" data-venue="${esc(venue.id)}" title="删除场地" aria-label="删除场地">×</button>
            </span>
          `).join('') : '<span class="empty-inline">尚未添加场地</span>'}
        </div>
      </div>
    </div>
  `;
}

function findZone(zoneId) {
  return state.project?.zones.find((zone) => zone.id === zoneId);
}

function findDate(dateId) {
  return state.project?.dates.find((item) => item.id === dateId);
}

function renameProject() {
  if (!state.project) return;
  openModal(`
    <div class="modal-head">
      <div><h3>重命名项目</h3><p>项目名称会显示在页面标题和导出的 Excel 中。</p></div>
      <button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>
    </div>
    <div class="modal-body">
      <label class="field-label" for="rename-input">项目名称</label>
      <input id="rename-input" class="input input-large" maxlength="40" value="${esc(state.project.name)}" autofocus>
    </div>
    <div class="modal-foot">
      <button class="btn btn-ghost" data-action="close-modal">取消</button>
      <button class="btn btn-primary" id="rename-save">保存名称</button>
    </div>
  `);
  const save = () => {
    const value = $('#rename-input').value.trim();
    if (!value) {
      toast('项目名称不能为空。', 'error');
      return;
    }
    state.project.name = value;
    saveProject();
    closeModal();
    render();
    toast('项目名称已更新。');
  };
  $('#rename-save').addEventListener('click', save);
  $('#rename-input').addEventListener('keydown', (event) => {
    if (event.key === 'Enter') save();
  });
}

function openZoneModal() {
  openModal(`
    <div class="modal-head">
      <div><h3>添加赛区</h3><p>赛区可以继续添加队伍和场地，名称随时可修改。</p></div>
      <button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>
    </div>
    <div class="modal-body">
      <label class="field-label" for="zone-name-input">赛区名称</label>
      <input id="zone-name-input" class="input" maxlength="30" placeholder="例如：东区赛区" autofocus>
    </div>
    <div class="modal-foot">
      <button class="btn btn-ghost" data-action="close-modal">取消</button>
      <button class="btn btn-primary" id="zone-save">添加赛区</button>
    </div>
  `);
  const save = () => {
    const name = $('#zone-name-input').value.trim();
    if (!name) {
      toast('请输入赛区名称。', 'error');
      return;
    }
    state.project.zones.push({ id: uid('zone'), name, teams: { men: [], women: [] }, venues: { men: [], women: [] } });
    invalidateDraw();
    saveProject();
    closeModal();
    render();
    toast('赛区已添加。');
  };
  $('#zone-save').addEventListener('click', save);
  $('#zone-name-input').addEventListener('keydown', (event) => {
    if (event.key === 'Enter') save();
  });
}

function openDateModal() {
  const defaultDate = futureISO(7);
  openModal(`
    <div class="modal-head">
      <div><h3>添加比赛日期</h3><p>会自动创建两个默认场次，之后可自由修改。</p></div>
      <button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>
    </div>
    <div class="modal-body">
      <label class="field-label" for="date-input">比赛日期</label>
      <input id="date-input" class="input" type="date" value="${defaultDate}" autofocus>
      <div class="card card-soft" style="margin-top:16px"><div class="card-body">
        <div class="zone-balance">
          <span class="chip">第一场 · 19:00-20:30</span>
          <span class="chip">第二场 · 20:30-22:00</span>
        </div>
      </div></div>
    </div>
    <div class="modal-foot">
      <button class="btn btn-ghost" data-action="close-modal">取消</button>
      <button class="btn btn-primary" id="date-save">添加日期</button>
    </div>
  `);
  const save = () => {
    const value = $('#date-input').value;
    if (!value) {
      toast('请选择比赛日期。', 'error');
      return;
    }
    if (state.project.dates.some((item) => item.date === value)) {
      toast('这个日期已经添加过了。', 'error');
      return;
    }
    state.project.dates.push({ id: uid('date'), date: value, label: dateLabelFromISO(value), sessions: makeSessions() });
    state.project.dates.sort((a, b) => a.date.localeCompare(b.date));
    invalidateSchedule();
    saveProject();
    closeModal();
    render();
    toast('比赛日期和默认场次已添加。');
  };
  $('#date-save').addEventListener('click', save);
}

function openBatchDateModal() {
  const startDefault = futureISO(7);
  const endDefault = futureISO(9);
  let templates = [
    { id: uid('batch'), ...DEFAULT_FIRST },
    { id: uid('batch'), ...DEFAULT_SECOND },
  ];

  openModal(
    '<div class="modal-head">' +
      '<div><h3>批量添加比赛时间</h3><p>选择日期范围，统一创建每日场次。已有日期会自动跳过。</p></div>' +
      '<button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>' +
    '</div>' +
    '<div class="modal-body">' +
      '<div class="form-grid">' +
        '<div><label class="field-label" for="batch-start">开始日期</label><input id="batch-start" class="input" type="date" value="' + startDefault + '"></div>' +
        '<div><label class="field-label" for="batch-end">结束日期</label><input id="batch-end" class="input" type="date" value="' + endDefault + '"></div>' +
      '</div>' +
      '<div class="section-title" style="margin-top:18px"><div><h4>日期过滤</h4><p>可以跳过周末，或跳过周一至周四只保留周五到周日。</p></div></div>' +
      '<div class="option-grid" style="grid-template-columns:repeat(3,minmax(0,1fr));margin-top:10px">' +
        BATCH_SKIP_MODES.map((mode, index) => (
          '<label class="option-card">' +
            '<input type="radio" name="batch-skip" value="' + mode.value + '" ' + (index === 0 ? 'checked' : '') + '>' +
            '<b>' + esc(mode.title) + '</b>' +
            '<small>' + esc(mode.hint) + '</small>' +
          '</label>'
        )).join('') +
      '</div>' +
      '<p class="field-hint">已有日期会自动跳过，不会重复添加。</p>' +
      '<div class="section-title" style="margin-top:20px"><div><h4>每日场次模板</h4><p>这些场次会应用到范围内的每个比赛日。</p></div><button class="btn btn-sm btn-ghost" id="batch-add-session">' + icon('plus') + ' 添加场次</button></div>' +
      '<div id="batch-session-list" class="stack"></div>' +
      '<div id="batch-preview" class="card card-soft" style="margin-top:16px"><div class="card-body small muted">正在计算新增日期…</div></div>' +
    '</div>' +
    '<div class="modal-foot">' +
      '<button class="btn btn-ghost" data-action="close-modal">取消</button>' +
      '<button class="btn btn-primary" id="batch-save">' + icon('calendar') + ' 批量添加</button>' +
    '</div>',
    { wide: true }
  );

  const list = $('#batch-session-list');
  const preview = $('#batch-preview');
  const currentSkipMode = () => $('input[name="batch-skip"]:checked')?.value || 'none';

  const updatePreview = () => {
    const start = $('#batch-start').value;
    const end = $('#batch-end').value;
    const skipMode = currentSkipMode();
    if (!start || !end) {
      preview.innerHTML = '<div class="card-body small muted">请选择开始和结束日期。</div>';
      return;
    }
    if (start > end) {
      preview.innerHTML = '<div class="card-body warning-box">结束日期不能早于开始日期。</div>';
      return;
    }
    const existing = new Set(state.project.dates.map((item) => item.date));
    const plan = planBatchDates(start, end, skipMode, existing);
    if (plan.overflow) {
      preview.innerHTML = '<div class="card-body warning-box">日期范围过长，请控制在一年以内。</div>';
      return;
    }
    if (!plan.days.length) {
      preview.innerHTML = '<div class="card-body warning-box">按当前过滤条件，所选范围内没有可新增的日期。</div>';
      return;
    }
    preview.innerHTML = '<div class="card-body">' +
      '<b style="font-size:13px">预计新增 ' + plan.days.length + ' 天，共 ' + (plan.days.length * templates.length) + ' 个场次</b>' +
      '<div class="zone-balance" style="margin-top:9px">' +
        '<span class="badge blue">每天 ' + templates.length + ' 场</span>' +
        '<span class="badge">跳过已有日期 ' + plan.existing + ' 天</span>' +
        (skipMode === 'weekend' ? '<span class="badge amber">跳过周末 ' + plan.weekend + ' 天</span>' : '') +
        (skipMode === 'mon-thu' ? '<span class="badge amber">跳过周一至周四 ' + plan.weekday + ' 天</span>' : '') +
        (plan.fridays ? '<span class="badge amber">含周五 ' + plan.fridays + ' 天</span>' : '') +
      '</div>' +
      '<p class="field-hint" style="margin-top:9px">周五的跨赛区比赛会按 n×n×n×n 计分，安排赛程时系统会尽量避开。</p>' +
    '</div>';
  };

  const refreshRows = () => {
    list.innerHTML = templates.map((template, index) => {
      return '<div class="session-row">' +
        '<span class="session-index">' + String(index + 1).padStart(2, '0') + '</span>' +
        '<input class="input session-name-input" value="' + esc(template.name) + '" maxlength="20" data-batch-field="name" data-batch-id="' + esc(template.id) + '" aria-label="场次名称">' +
        '<input class="input time-start" type="time" value="' + esc(template.start) + '" data-batch-field="start" data-batch-id="' + esc(template.id) + '" aria-label="开始时间">' +
        '<span class="time-sep">—</span>' +
        '<input class="input time-end" type="time" value="' + esc(template.end) + '" data-batch-field="end" data-batch-id="' + esc(template.id) + '" aria-label="结束时间">' +
        '<button class="icon-button" data-batch-remove="' + esc(template.id) + '" title="删除场次">' + icon('trash') + '</button>' +
      '</div>';
    }).join('');
    updatePreview();
  };

  list.addEventListener('change', (event) => {
    const field = event.target.closest('[data-batch-field]');
    if (!field) return;
    const template = templates.find((item) => item.id === field.dataset.batchId);
    if (!template) return;
    template[field.dataset.batchField] = field.value;
    updatePreview();
  });

  list.addEventListener('click', (event) => {
    const button = event.target.closest('[data-batch-remove]');
    if (!button) return;
    if (templates.length <= 1) {
      toast('至少保留一个场次模板。', 'error');
      return;
    }
    templates = templates.filter((item) => item.id !== button.dataset.batchRemove);
    refreshRows();
  });

  $('#batch-add-session').addEventListener('click', () => {
    const last = templates[templates.length - 1];
    const startMinutes = last?.end ? timeToMinutes(last.end) : 19 * 60;
    templates.push({
      id: uid('batch'),
      name: '第' + (templates.length + 1) + '场',
      start: minutesToTime(startMinutes),
      end: minutesToTime(startMinutes + 90),
    });
    refreshRows();
  });

  $('#batch-start').addEventListener('change', updatePreview);
  $('#batch-end').addEventListener('change', updatePreview);
  $$('input[name="batch-skip"]').forEach((input) => input.addEventListener('change', updatePreview));

  $('#batch-save').addEventListener('click', () => {
    const start = $('#batch-start').value;
    const end = $('#batch-end').value;
    const skipMode = currentSkipMode();
    if (!start || !end || start > end) {
      toast('请选择有效的日期范围。', 'error');
      return;
    }
    const timeKeys = new Set();
    for (const template of templates) {
      const name = template.name.trim();
      if (!name || !template.start || !template.end) {
        toast('请补全场次名称和时间。', 'error');
        return;
      }
      if (timeToMinutes(template.end) <= timeToMinutes(template.start)) {
        toast(name + ' 的结束时间必须晚于开始时间。', 'error');
        return;
      }
      const key = template.start + '-' + template.end;
      if (timeKeys.has(key)) {
        toast('场次模板中存在重复时间：' + key, 'error');
        return;
      }
      timeKeys.add(key);
    }

    const existing = new Set(state.project.dates.map((item) => item.date));
    const plan = planBatchDates(start, end, skipMode, existing);
    if (plan.overflow) {
      toast('日期范围过长，请控制在一年以内。', 'error');
      return;
    }
    if (!plan.days.length) {
      toast('所选范围内没有可新增的日期。', 'error');
      return;
    }
    for (const cursor of plan.days) {
      state.project.dates.push({
        id: uid('date'),
        date: cursor,
        label: dateLabelFromISO(cursor),
        sessions: templates.map((template) => ({
          id: uid('session'),
          name: template.name.trim(),
          start: template.start,
          end: template.end,
        })),
      });
    }
    state.project.dates.sort((a, b) => a.date.localeCompare(b.date));
    invalidateSchedule();
    saveProject();
    closeModal();
    render();
    const fridayNote = plan.fridays ? '（其中周五 ' + plan.fridays + ' 天）' : '';
    toast('已批量添加 ' + plan.days.length + ' 天、' + (plan.days.length * templates.length) + ' 个场次' + fridayNote + '。');
  });

  refreshRows();
}

function openTeamModal(zoneId, genderKey, teamId = null) {
  const zone = findZone(zoneId);
  if (!zone) return;
  const gender = GENDERS.find((item) => item.key === genderKey) || GENDERS[0];
  const existing = teamId ? (zone.teams[genderKey] || []).find((team) => team.id === teamId) : null;
  openModal(`
    <div class="modal-head">
      <div><h3>${existing ? '编辑队伍' : '添加队伍'}</h3><p>${esc(zone.name)} · 队伍会随所属赛区参与同性别组抽签。</p></div>
      <button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>
    </div>
    <div class="modal-body">
      <div class="form-grid">
        <div class="span-2">
          <label class="field-label" for="team-name-input">队伍名称</label>
          <input id="team-name-input" class="input" maxlength="40" value="${esc(existing?.name || '')}" placeholder="例如：东区飞羽队" autofocus>
        </div>
        <div>
          <label class="field-label" for="team-gender-input">性别组</label>
          <select id="team-gender-input" class="select">
            ${GENDERS.map((item) => `<option value="${item.key}" ${item.key === genderKey ? 'selected' : ''}>${item.label}</option>`).join('')}
          </select>
        </div>
        <div>
          <label class="field-label">种子权</label>
          <label class="checkbox-row"><input id="team-seed-input" type="checkbox" ${existing?.seed ? 'checked' : ''}> 拥有种子权（默认无）</label>
        </div>
      </div>
      <p class="field-hint">种子队会优先平均分配到男子/女子两个小组中；同一赛区的队伍也会尽量均衡分布。</p>
    </div>
    <div class="modal-foot">
      <button class="btn btn-ghost" data-action="close-modal">取消</button>
      <button class="btn btn-primary" id="team-save">${existing ? '保存修改' : '添加队伍'}</button>
    </div>
  `);
  const save = () => {
    const name = $('#team-name-input').value.trim();
    const targetGender = $('#team-gender-input').value;
    const seed = $('#team-seed-input').checked;
    if (!name) {
      toast('请输入队伍名称。', 'error');
      return;
    }
    const targetTeams = zone.teams[targetGender] || (zone.teams[targetGender] = []);
    if (targetTeams.some((team) => team.name === name && team.id !== teamId)) {
      toast('该赛区同一性别组中已存在同名队伍。', 'error');
      return;
    }
    if (existing) {
      const sourceTeams = zone.teams[genderKey] || [];
      const index = sourceTeams.findIndex((team) => team.id === teamId);
      if (index >= 0) sourceTeams.splice(index, 1);
      targetTeams.push({ ...existing, name, seed });
    } else {
      targetTeams.push({ id: uid('team'), name, seed });
    }
    invalidateDraw();
    saveProject();
    closeModal();
    render();
    toast(existing ? '队伍信息已更新。' : '队伍已添加。');
  };
  $('#team-save').addEventListener('click', save);
  $('#team-name-input').addEventListener('keydown', (event) => {
    if (event.key === 'Enter') save();
  });
}

function openVenueModal(zoneId, genderKey, venueId = null) {
  const zone = findZone(zoneId);
  if (!zone) return;
  const existing = venueId ? (zone.venues[genderKey] || []).find((venue) => venue.id === venueId) : null;
  openModal(`
    <div class="modal-head">
      <div><h3>${existing ? '编辑场地' : '添加场地'}</h3><p>${esc(zone.name)} · 场地只用于对应性别组的比赛。</p></div>
      <button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>
    </div>
    <div class="modal-body">
      <div class="form-grid">
        <div class="span-2">
          <label class="field-label" for="venue-name-input">场地名称</label>
          <input id="venue-name-input" class="input" maxlength="40" value="${esc(existing?.name || '')}" placeholder="例如：1 号场地" autofocus>
        </div>
        <div class="span-2">
          <label class="field-label" for="venue-gender-input">场地类型</label>
          <select id="venue-gender-input" class="select">
            ${GENDERS.map((item) => `<option value="${item.key}" ${item.key === genderKey ? 'selected' : ''}>${item.label}场地</option>`).join('')}
          </select>
        </div>
      </div>
    </div>
    <div class="modal-foot">
      <button class="btn btn-ghost" data-action="close-modal">取消</button>
      <button class="btn btn-primary" id="venue-save">${existing ? '保存修改' : '添加场地'}</button>
    </div>
  `);
  const save = () => {
    const name = $('#venue-name-input').value.trim();
    const targetGender = $('#venue-gender-input').value;
    if (!name) {
      toast('请输入场地名称。', 'error');
      return;
    }
    const targetVenues = zone.venues[targetGender] || (zone.venues[targetGender] = []);
    if (targetVenues.some((venue) => venue.name === name && venue.id !== venueId)) {
      toast('该赛区同一性别组中已存在同名场地。', 'error');
      return;
    }
    if (existing) {
      const sourceVenues = zone.venues[genderKey] || [];
      const index = sourceVenues.findIndex((venue) => venue.id === venueId);
      if (index >= 0) sourceVenues.splice(index, 1);
      targetVenues.push({ ...existing, name });
    } else {
      targetVenues.push({ id: uid('venue'), name });
    }
    invalidateSchedule();
    saveProject();
    closeModal();
    render();
    toast(existing ? '场地信息已更新。' : '场地已添加。');
  };
  $('#venue-save').addEventListener('click', save);
  $('#venue-name-input').addEventListener('keydown', (event) => {
    if (event.key === 'Enter') save();
  });
}

async function runDraw() {
  const issues = baseIssues();
  if (issues.length) {
    openModal(`
      <div class="modal-head">
        <div><h3>还不能开始抽签</h3><p>请先补全基础资料。</p></div>
        <button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>
      </div>
      <div class="modal-body">
        <div class="checklist">
          ${issues.map((issue) => `<div class="check-item bad"><i>!</i><span>${esc(issue)}</span></div>`).join('')}
        </div>
      </div>
      <div class="modal-foot"><button class="btn btn-primary" data-action="close-modal">返回检查</button></div>
    `);
    return;
  }
  showLoading('正在执行种子均衡抽签', '正在平衡赛区、种子权与小组人数…');
  try {
    const data = await api('/api/draw', { project: state.project });
    state.project.draw = data.draw;
    state.project.schedule = null;
    state.project.referees = null;
    saveProject();
    go('draw');
    toast('抽签完成，种子权与赛区已尽量均衡分布。');
  } catch (error) {
    showFailureModal('抽签失败', error);
  } finally {
    hideLoading();
  }
}

function teamMetaMap(project = state.project) {
  const map = {};
  for (const zone of project?.zones || []) {
    for (const gender of GENDERS) {
      for (const team of zone.teams?.[gender.key] || []) {
        map[team.id] = {
          id: team.id,
          name: team.name,
          seed: Boolean(team.seed),
          zoneId: zone.id,
          zoneName: zone.name,
          gender: gender.key,
        };
      }
    }
  }
  return map;
}

function refreshGroupMeta(group, meta) {
  const zoneCounter = {};
  let seedCount = 0;
  for (const teamId of group.teamIds || []) {
    const team = meta[teamId];
    if (!team) continue;
    if (team.seed) seedCount += 1;
    const entry = zoneCounter[team.zoneId] || { zoneId: team.zoneId, zoneName: team.zoneName, count: 0 };
    entry.count += 1;
    zoneCounter[team.zoneId] = entry;
  }
  group.seedCount = seedCount;
  group.zoneBreakdown = Object.values(zoneCounter).sort((a, b) => String(a.zoneId).localeCompare(String(b.zoneId)));
}

function sortGroupTeams(group, meta) {
  group.teamIds.sort((leftId, rightId) => {
    const left = meta[leftId] || {};
    const right = meta[rightId] || {};
    if (Boolean(left.seed) !== Boolean(right.seed)) return left.seed ? -1 : 1;
    const zoneCompare = String(left.zoneName || '').localeCompare(String(right.zoneName || ''), 'zh');
    if (zoneCompare !== 0) return zoneCompare;
    return String(left.name || '').localeCompare(String(right.name || ''), 'zh');
  });
}

function swapDrawTeams(genderKey, groupId, teamId, targetGroupId, targetTeamId) {
  const genderDraw = state.project?.draw?.groups?.[genderKey];
  if (!genderDraw) return false;
  const group = (genderDraw.groups || []).find((item) => item.id === groupId);
  const target = (genderDraw.groups || []).find((item) => item.id === targetGroupId);
  if (!group || !target) return false;
  const leftIndex = (group.teamIds || []).indexOf(teamId);
  const rightIndex = (target.teamIds || []).indexOf(targetTeamId);
  if (leftIndex < 0 || rightIndex < 0) return false;

  group.teamIds[leftIndex] = targetTeamId;
  target.teamIds[rightIndex] = teamId;
  const meta = teamMetaMap();
  sortGroupTeams(group, meta);
  sortGroupTeams(target, meta);
  refreshGroupMeta(group, meta);
  refreshGroupMeta(target, meta);
  state.project.draw.manualEdits = Number(state.project.draw.manualEdits || 0) + 1;
  state.project.draw.manualEditedAt = new Date().toISOString();
  invalidateSchedule();
  saveProject();
  return true;
}

function openSwapTeamModal(genderKey, groupId, teamId) {
  const genderDraw = state.project?.draw?.groups?.[genderKey];
  if (!genderDraw) return;
  const group = (genderDraw.groups || []).find((item) => item.id === groupId);
  const other = (genderDraw.groups || []).find((item) => item.id !== groupId);
  if (!group || !other) {
    toast('找不到可以交换的另一个小组。', 'error');
    return;
  }
  const meta = teamMetaMap();
  const current = meta[teamId] || { name: '所选队伍' };
  const candidates = (other.teamIds || []).map((id) => meta[id] || { id, name: '未知队伍', zoneName: '' });
  openModal(`
    <div class="modal-head">
      <div>
        <h3>调整抽签结果</h3>
        <p>把「${esc(current.name)}」与「${esc(other.name)}」中的一支队伍对调，两个小组人数保持不变。</p>
      </div>
      <button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>
    </div>
    <div class="modal-body">
      <div class="warning-box" style="margin-bottom:14px">手动调整会改变小组对阵；已生成的赛程与义务裁判将失效，需要重新生成。</div>
      ${candidates.length ? `
        <table class="score-table">
          <thead><tr><th>队伍</th><th>赛区</th><th>种子权</th><th>操作</th></tr></thead>
          <tbody>
            ${candidates.map((team) => `<tr>
              <td>${esc(team.name)}</td>
              <td>${esc(team.zoneName || '')}</td>
              <td>${team.seed ? '★ 种子' : '—'}</td>
              <td><button class="btn btn-xs btn-ghost" data-action="confirm-swap" data-gender="${esc(genderKey)}" data-group="${esc(group.id)}" data-team="${esc(teamId)}" data-target-group="${esc(other.id)}" data-target-team="${esc(team.id)}">与它交换</button></td>
            </tr>`).join('')}
          </tbody>
        </table>
      ` : `<div class="empty-inline">${esc(other.name)} 暂时没有队伍可以交换。</div>`}
    </div>
    <div class="modal-foot"><button class="btn btn-ghost" data-action="close-modal">取消</button></div>
  `, { wide: true });
}

function renderDraw() {
  const p = state.project;
  const issues = baseIssues(p);
  if (!p.draw) {
    return `
      <div class="page-head">
        <div><p class="kicker">02 · 抽签分组</p><h3>把队伍平均分进两个小组</h3><p>同一性别组的所有赛区队伍合并后分成 A/B 两组；种子权优先平均分配，其余队伍按赛区尽量均衡。</p></div>
      </div>
      <section class="card">
        <div class="empty-state">
          <div class="empty-icon">${icon('shuffle')}</div>
          <h4>${issues.length ? '先完成基础设置' : '准备就绪，可以开始抽签'}</h4>
          <p>${issues.length ? '抽签需要至少两个比赛日期之外的完整队伍与场地资料。请根据下列清单补齐。' : '系统会自动进行多轮随机平衡，优先保证种子权、小组人数和赛区分布均衡。'}</p>
          <div class="checklist">
            ${(issues.length ? issues : ['每个性别组至少 2 支队伍', '每个有队伍的赛区配置对应性别场地', '比赛日期与场次已就绪']).map((issue) => `<div class="check-item ${issues.length ? 'bad' : ''}"><i>${issues.length ? '!' : '✓'}</i><span>${esc(issue)}</span></div>`).join('')}
          </div>
          <div class="empty-actions">
            ${issues.length ? `<button class="btn btn-primary" data-action="nav" data-view="setup">返回基础设置</button>` : `<button class="btn btn-primary" data-action="draw">${icon('shuffle')} 开始抽签</button>`}
          </div>
        </div>
      </section>
    `;
  }

  const teams = {};
  for (const zone of p.zones) {
    for (const gender of GENDERS) {
      for (const team of zone.teams?.[gender.key] || []) {
        teams[team.id] = { ...team, zoneName: zone.name, zoneId: zone.id, gender: gender.key };
      }
    }
  }
  const groups = GENDERS.flatMap((gender) => {
    const genderDraw = p.draw.groups?.[gender.key];
    return (genderDraw?.groups || []).map((group) => ({ ...group, gender }));
  });
  const title = groups.map((group) => `${group.name} ${group.teamIds.length}队`).join(' · ');
  const manualEdits = Number(p.draw.manualEdits || 0);
  return `
    <div class="draw-banner">
      <p class="kicker" style="color:#8fc0ff">DRAW COMPLETE${manualEdits ? ' · MANUAL ADJUSTED' : ''}</p>
      <h3>抽签结果已生成${manualEdits ? '（已手动调整）' : ''}</h3>
      <p>${esc(title)}。${manualEdits ? `已手动交换 ${manualEdits} 次，` : ''}种子权队伍已优先平均分配到两个小组，非种子队伍按赛区尽量均衡；奇数队伍时允许一组多 1 支。需要微调时点击队伍右侧的“交换”。</p>
      <div class="banner-actions">
        <button class="btn btn-ghost" data-action="draw">重新抽签</button>
        <button class="btn btn-teal" data-action="open-schedule-modal">下一步：赛事安排 ${icon('arrow')}</button>
      </div>
    </div>
    <div class="group-grid" style="margin-top:20px">
      ${groups.map((group) => `
        <section class="card group-card ${group.gender.key === 'women' ? 'women' : ''}">
          <div class="group-head">
            <h4>${esc(group.name)}</h4>
            <div class="group-meta">
              <span class="badge ${group.gender.key === 'women' ? 'rose' : 'blue'}">${group.gender.label}</span>
              <span class="badge amber">${group.seedCount} 支种子队</span>
              <span class="badge">${group.teamIds.length} 支队伍</span>
            </div>
          </div>
          <div class="group-team-list">
            ${group.teamIds.map((teamId) => {
              const team = teams[teamId] || { name: '未知队伍', zoneName: '', seed: false };
              return `<div class="group-team ${group.gender.key === 'women' ? 'women' : ''}">
                <span class="team-avatar">${esc(team.name.slice(0, 1))}</span>
                <span class="group-team-main"><b>${esc(team.name)}</b><small>${esc(team.zoneName)}</small></span>
                ${team.seed ? '<span class="seed-badge">种子</span>' : ''}
                <button class="btn btn-xs btn-ghost" style="margin-left:auto" data-action="swap-team" data-gender="${esc(group.gender.key)}" data-group="${esc(group.id)}" data-team="${esc(teamId)}" title="与另一组队伍交换">交换</button>
              </div>`;
            }).join('')}
          </div>
          <div style="padding:0 20px 18px">
            <div class="zone-balance">
              ${(group.zoneBreakdown || []).map((item) => `<span class="badge">${esc(item.zoneName)} · ${item.count}</span>`).join('')}
            </div>
          </div>
        </section>
      `).join('')}
    </div>
    <div class="card" style="margin-top:18px"><div class="card-body" style="display:flex;gap:14px;align-items:center;flex-wrap:wrap">
      <span class="stat-icon" style="background:var(--amber-soft);color:var(--amber)">${icon('spark')}</span>
      <div style="flex:1;min-width:220px">
        <b style="display:block;font-size:13px">抽签原则与手动调整</b>
        <span class="small muted">种子权优先均衡；非种子队伍也按人数均衡；在满足前两项的前提下，尽量让各赛区在同一小组中的队伍数量接近。点“交换”可把一支队伍与另一组的一支队伍对调（两组人数不变）；调整后已生成的赛程与义务裁判会失效，需要重新生成。</span>
      </div>
      <button class="btn btn-sm btn-ghost" data-action="nav" data-view="setup">返回调整基础资料</button>
    </div></div>
  `;
}


function lockedView(kicker, title, text, actionView, actionLabel) {
  return `
    <div class="page-head">
      <div><p class="kicker">${esc(kicker)}</p><h3>${esc(title)}</h3><p>${esc(text)}</p></div>
    </div>
    <section class="card"><div class="empty-state">
      <div class="empty-icon">${icon('lock')}</div>
      <h4>当前步骤尚未解锁</h4>
      <p>请先完成前置步骤，系统会在数据就绪后自动开放这里的功能。</p>
      <div class="empty-actions"><button class="btn btn-primary" data-action="nav" data-view="${actionView}">${esc(actionLabel)}</button></div>
    </div></section>
  `;
}

function openScheduleModal() {
  if (!state.project.draw) {
    toast('请先完成抽签。', 'error');
    return;
  }
  const current = state.project.schedule?.allowMultiplePerDay;
  openModal(`
    <div class="modal-head">
      <div>
        <h3>赛事安排（含义务裁判）</h3>
        <p>开始前请确认一个队伍一天是否可以进行多场比赛；系统会同时完成赛程与义务裁判安排。</p>
      </div>
      <button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>
    </div>
    <div class="modal-body">
      <div class="option-grid">
        <label class="option-card">
          <input type="radio" name="allow-multiple" value="no" ${current === true ? '' : 'checked'}>
          <b>每天最多 1 场</b>
          <small>同一队伍一天只能安排一场比赛，赛程更分散，但需要更多日期。</small>
        </label>
        <label class="option-card">
          <input type="radio" name="allow-multiple" value="yes" ${current === true ? 'checked' : ''}>
          <b>允许一天多赛</b>
          <small>同一队伍一天可打多场，仅要求同一时段不能同时上场、当天不能跨赛区。</small>
        </label>
      </div>
      <div class="rule-list">
        <div class="rule"><i>1</i><span>同一队伍一天内不可跨赛区比赛。</span></div>
        <div class="rule"><i>2</i><span>同一队伍在同一时间段不可进行多场比赛。</span></div>
        <div class="rule"><i>3</i><span>比赛只能安排在该场次对应性别组的赛区场地内。</span></div>
        <div class="rule"><i>4</i><span>系统会搜索最多 50 套可行方案，按“周五跨赛区 n 次记 n×n×n×n 分”评分，分数越低越优，并由低向高逐一尝试义务裁判安排，采用第一套可完成的方案。</span></div>
      </div>
      <p class="modal-note">评分口径：某队在周五到本队赛区之外的场地比赛记 1 次；全队累计 n 次即记 n⁴ 分（1、16、81、256…），所有队伍相加为方案总分。它不是赛果分，而是“出行成本分”，越低越理想。</p>
    </div>
    <div class="modal-foot">
      <button class="btn btn-ghost" data-action="close-modal">取消</button>
      <button class="btn btn-primary" id="schedule-confirm">${icon('calendar')} 生成赛程与义务裁判</button>
    </div>
  `);
  $('#schedule-confirm').addEventListener('click', () => {
    const allow = $('input[name="allow-multiple"]:checked')?.value === 'yes';
    closeModal();
    runSchedule(allow);
  });
}

async function runSchedule(allowMultiple) {
  showLoading(
    '正在生成赛程与义务裁判',
    allowMultiple
      ? '正在搜索 50 套赛程，并按评分由低向高检查裁判安排…'
      : '正在搜索 50 套赛程，并按评分由低向高检查每天最多一场条件下的裁判安排…',
  );
  try {
    const data = await api('/api/schedule', {
      project: state.project,
      allowMultiplePerDay: allowMultiple,
      desiredCandidates: 50,
    });
    state.project.schedule = data.schedule;
    state.project.referees = data.referees;
    saveProject();
    go('schedule');
    const selection = data.schedule.refereeSelection || {};
    const rank = selection.selectedRank || 1;
    const tried = selection.candidatesTried || 1;
    if (rank > 1) {
      toast(`已按评分由低向高尝试 ${tried} 套，第 ${rank} 套可完成裁判安排；赛程与义务裁判已同时生成。`, 'success');
    } else if (data.schedule.candidatesGenerated < 50) {
      toast(`已生成 ${data.schedule.candidatesGenerated} 套可行方案，最低分方案已完成赛程与义务裁判安排。`, 'success');
    } else {
      toast(`已生成 50 套方案，最低评分 ${data.schedule.score} 分，赛程与义务裁判已同时完成。`);
    }
  } catch (error) {
    showFailureModal('赛事安排失败', error);
  } finally {
    hideLoading();
  }
}

function renderSchedule() {
  const p = state.project;
  if (!p.draw) {
    return lockedView('03 · 赛程安排', '赛程安排', '赛程需要基于抽签后的小组对阵生成。', 'draw', '先完成抽签');
  }
  if (!p.schedule) {
    return `
      <div class="page-head">
        <div><p class="kicker">03 · 赛程安排</p><h3>赛程与义务裁判一次完成</h3><p>系统会生成最多 50 套满足硬性约束的赛程，按“周五跨赛区 n 次记 n×n×n×n 分”评分（越低越优），并由低向高逐一尝试义务裁判安排，采用第一套可完成的方案。</p></div>
        <div class="page-actions"><button class="btn btn-primary" data-action="open-schedule-modal">${icon('calendar')} 赛事安排</button></div>
      </div>
      <section class="card"><div class="empty-state">
        <div class="empty-icon">${icon('calendar')}</div>
        <h4>抽签已完成，可以安排赛程</h4>
        <p>开始后会询问“同一队伍一天是否可进行多场比赛”，然后自动搜索 50 套方案，并在评分排序后同步完成义务裁判安排。</p>
        <div class="checklist">
          <div class="check-item"><i>✓</i><span>同一队伍一天中不可跨赛区比赛</span></div>
          <div class="check-item"><i>✓</i><span>同一队伍同一时间段不可进行多场比赛</span></div>
          <div class="check-item"><i>✓</i><span>队伍只能在自己赛区或对手赛区的对应性别场地完成比赛</span></div>
          <div class="check-item"><i>✓</i><span>优先把跨赛区比赛安排在非周五，评分越低越优</span></div>
        </div>
        <div class="empty-actions"><button class="btn btn-primary" data-action="open-schedule-modal">${icon('calendar')} 开始生成赛程与裁判</button></div>
      </div></section>
    `;
  }

  const schedule = p.schedule;
  const selection = schedule.refereeSelection || {};
  const selectedRank = selection.selectedRank || 1;
  const candidatesTried = selection.candidatesTried || 1;
  ensureScheduleFilters();
  const filtered = schedule.matches.filter((match) => {
    if (state.filters.date !== 'all' && match.dateId !== state.filters.date) return false;
    if (state.filters.gender !== 'all' && match.gender !== state.filters.gender) return false;
    if (state.filters.zone !== 'all' && match.zoneId !== state.filters.zone) return false;
    return true;
  });
  const dates = [...p.dates].sort((a, b) => a.date.localeCompare(b.date)).filter((item) => filtered.some((match) => match.dateId === item.id));
  const refMap = {};
  for (const assignment of p.referees?.assignments || []) refMap[assignment.matchId] = assignment.refereeNames;
  const scoreDetails = schedule.scoreDetails || {};
  const scoreEvents = scoreDetails.events || [];
  const scoreTeams = scoreDetails.teams || [];
  const scoreFridayDates = scoreDetails.fridayDates || [];
  const optimization = schedule.optimization || {};
  const ilsApplied = Number(optimization.ilsAccepted || 0) > 0;
  const scoreByMatch = {};
  for (const event of scoreEvents) {
    if (!scoreByMatch[event.matchId]) scoreByMatch[event.matchId] = [];
    scoreByMatch[event.matchId].push(event);
  }

  return `
    <div class="page-head">
      <div><p class="kicker">03 · 赛程安排</p><h3>赛程与义务裁判已同时生成</h3><p>已按评分由低向高检查 ${candidatesTried} 套方案，采用${selectedRank === 1 ? '最低分' : `第 ${selectedRank} 低分`}且可完成义务裁判安排的一套${ilsApplied ? `；候选池还做了 ${optimization.ilsRounds} 轮二次调整，最高分从 ${optimization.scoreBefore} 降到 ${optimization.scoreAfter}` : ''}。</p></div>
      <div class="page-actions">
        <button class="btn btn-ghost" data-action="show-candidates">${icon('spark')} 查看方案评分</button>
        <button class="btn btn-ghost" data-action="open-schedule-modal">重新安排</button>
        ${p.referees ? `<button class="btn btn-ghost" data-action="nav" data-view="referees">查看义务裁判</button>` : ''}
        <button class="btn btn-teal" data-action="nav" data-view="${p.referees ? 'export' : 'referees'}">${p.referees ? '下一步：导出 Excel' : '补排义务裁判'} ${icon('arrow')}</button>
      </div>
    </div>

    <div class="summary-strip">
      <div class="summary-cell"><span>比赛场次</span><b>${schedule.matches.length}</b><small>场完整对阵</small></div>
      <div class="summary-cell"><span>方案评分</span><b>${schedule.score}</b><small>${selectedRank === 1 ? '最低分且裁判可行' : `第 ${selectedRank} 低分的裁判可行方案`}</small></div>
      <div class="summary-cell"><span>可行方案</span><b>${schedule.candidatesGenerated}</b><small>${schedule.candidatesGenerated >= 50 ? '共搜索 50 套' : '受约束数量限制'}</small></div>
      <div class="summary-cell"><span>裁判筛选</span><b>${candidatesTried}</b><small>由低向高尝试 ${candidatesTried} 套</small></div>
    </div>

    <div class="filter-bar">
      <select class="select" data-filter="date" aria-label="按日期筛选">
        <option value="all">全部日期</option>
        ${p.dates.map((item) => `<option value="${esc(item.id)}" ${state.filters.date === item.id ? 'selected' : ''}>${esc(item.label)}</option>`).join('')}
      </select>
      <select class="select" data-filter="gender" aria-label="按性别筛选">
        <option value="all">全部性别组</option>
        ${GENDERS.map((gender) => `<option value="${gender.key}" ${state.filters.gender === gender.key ? 'selected' : ''}>${gender.label}</option>`).join('')}
      </select>
      <select class="select" data-filter="zone" aria-label="按赛区筛选">
        <option value="all">全部赛区</option>
        ${p.zones.map((zone) => `<option value="${esc(zone.id)}" ${state.filters.zone === zone.id ? 'selected' : ''}>${esc(zone.name)}</option>`).join('')}
      </select>
      <span class="badge blue" style="margin-left:auto">显示 ${filtered.length} / ${schedule.matches.length} 场</span>
    </div>

    <div class="stack">
      ${dates.length ? dates.map((item) => renderScheduleDate(item, filtered, refMap, scoreByMatch)).join('') : `<section class="card"><div class="empty-state"><h4>没有符合筛选条件的比赛</h4><p>调整上方筛选条件后再查看。</p></div></section>`}
    </div>

    <section class="card" style="margin-top:18px">
      <div class="card-head">
        <div>
          <div class="section-title" style="margin-bottom:0"><h4>评分来源</h4></div>
          <p class="small muted" style="margin:5px 0 0">总分 = Σ 各队 n×n×n×n。下表逐条列出计入分数的“周五跨赛区”比赛，可核对每一分来自哪一场。</p>
        </div>
        <div class="zone-balance">
          <span class="badge teal">方案总分 ${schedule.score}</span>
          <span class="badge amber">周五跨赛区 ${scoreDetails.fridayCrossCount ?? 0} 次</span>
          <span class="badge">周五 ${scoreFridayDates.length} 天</span>
          ${optimization.lowerBound != null && schedule.score <= optimization.lowerBound
            ? `<span class="badge teal">已达理论下界 ${optimization.lowerBound} 分</span>`
            : (ilsApplied ? `<span class="badge blue">二次调整：较优方案 ${optimization.scoreBefore} → ${optimization.scoreAfter} 分</span>` : '')}
        </div>
      </div>
      ${!hasCurrentScheduleScore(schedule) ? `
        <div class="card-body">
          <div class="warning-box">这套赛程由旧版评分规则生成，缺少计分明细。请点击右上角“重新安排”重新生成赛程。</div>
        </div>
      ` : scoreEvents.length ? `
        <div style="overflow:auto">
          <table class="score-table">
            <thead>
              <tr><th>#</th><th>队伍</th><th>日期（周五）</th><th>时段</th><th>对阵</th><th>比赛场地</th><th>该队第 n 次</th><th>累计分数</th></tr>
            </thead>
            <tbody>
              ${scoreEvents.map((event, index) => `<tr>
                <td>${index + 1}</td>
                <td>${esc(event.teamName)}<span class="small muted">（${esc(event.zoneName || '')}）</span></td>
                <td>${esc(event.dateLabel)} ${esc(event.weekdayLabel || '')}</td>
                <td>${esc(event.sessionName || '')}${event.start ? ` ${esc(event.start)}` : ''}</td>
                <td>${esc(event.teamName)} vs ${esc(event.opponentName || '')}</td>
                <td>${esc(event.venueZoneName || '')} · ${esc(event.venueName || '')}</td>
                <td>第 ${event.nth} 次 → ${event.nth}×${event.nth}×${event.nth}×${event.nth}</td>
                <td><b>${event.cumulativePoints ?? event.points ?? 0}</b></td>
              </tr>`).join('')}
            </tbody>
          </table>
        </div>
        <div class="card-body" style="display:flex;flex-wrap:wrap;gap:8px;align-items:center">
          <span class="badge blue">各队小计</span>
          ${scoreTeams.map((team) => `<span class="chip venue">${esc(team.teamName)} · ${team.fridayCrossCount} 次 · ${team.points} 分</span>`).join('')}
        </div>
      ` : `
        <div class="card-body">
          <div style="display:flex;align-items:center;gap:10px;color:var(--teal);font-size:13px;font-weight:700">
            <span class="stat-icon" style="background:var(--teal-soft);color:var(--teal)">${icon('check')}</span>
            本方案没有任何“周五跨赛区”比赛，评分为 0 分（最理想），因此没有计分明细。
          </div>
          <div class="zone-balance" style="margin-top:10px">
            <span class="badge">项目中的周五日期 ${scoreFridayDates.length ? scoreFridayDates.map((item) => esc(item.label)).join('、') : '无'}</span>
            <span class="badge">这些日期的跨赛区比赛均为 0 场</span>
          </div>
        </div>
      `}
    </section>

    <div class="card" style="margin-top:18px"><div class="card-body" style="display:flex;align-items:center;gap:14px;flex-wrap:wrap">
      <span class="stat-icon" style="background:var(--teal-soft);color:var(--teal)">${icon('check')}</span>
      <div style="flex:1;min-width:240px">
        <b style="display:block;font-size:13px">赛程评分口径（越低越优）</b>
        <span class="small muted">某队在周五到本队赛区之外的场地比赛记 1 次；累计 n 次记 n×n×n×n 分（1、16、81、256…）。周五以外的跨赛区比赛不计分，全部队伍相加即为方案总分。</span>
      </div>
      <button class="btn btn-sm btn-teal" data-action="nav" data-view="${p.referees ? 'export' : 'referees'}">${p.referees ? '下一步：导出 Excel' : '补排义务裁判'} ${icon('arrow')}</button>
    </div></div>
  `;
}

function ensureScheduleFilters() {
  const p = state.project;
  if (state.filters.date !== 'all' && !p.dates.some((item) => item.id === state.filters.date)) state.filters.date = 'all';
  if (state.filters.gender !== 'all' && !GENDERS.some((item) => item.key === state.filters.gender)) state.filters.gender = 'all';
  if (state.filters.zone !== 'all' && !p.zones.some((item) => item.id === state.filters.zone)) state.filters.zone = 'all';
}

function renderScheduleDate(dateItem, matches, refMap, scoreByMatch = {}) {
  const dateMatches = matches.filter((match) => match.dateId === dateItem.id);
  const sessions = [...(dateItem.sessions || [])].sort((a, b) => a.start.localeCompare(b.start));
  const badge = dateBadge(dateItem.date);
  const weekday = weekdayLabel(dateItem.date);
  const friday = isFridayISO(dateItem.date);
  const crossZoneCount = dateMatches.filter((match) => match.teamA.zoneId !== match.teamB.zoneId).length;
  const scoredOnDate = Object.values(scoreByMatch).flat().filter((event) => event.date === dateItem.date);
  return `
    <section class="card schedule-date">
      <div class="schedule-date-head">
        <div class="date-badge"><b>${esc(badge.day)}</b><small>${esc(badge.month)}</small></div>
        <div><h4>${esc(dateItem.label)}</h4><span>${dateMatches.length} 场比赛 · ${sessions.filter((session) => dateMatches.some((match) => match.sessionId === session.id)).length} 个场次 · ${esc(weekday)}</span></div>
        <span class="spacer"></span>
        ${scoredOnDate.length ? `<span class="badge amber">计分 ${scoredOnDate.length} 人次</span>` : ''}
        ${friday ? `<span class="badge amber">周五 · 跨赛区计分</span>` : `<span class="badge teal">${esc(weekday)} · 跨赛区不计分</span>`}
        ${crossZoneCount ? `<span class="badge">跨赛区 ${crossZoneCount} 场</span>` : ''}
        <span class="badge teal">当天不可跨赛区</span>
      </div>
      ${sessions.map((session) => {
        const sessionMatches = dateMatches.filter((match) => match.sessionId === session.id);
        if (!sessionMatches.length) return '';
        return `<div class="session-block">
          <div class="session-label"><b>${esc(session.name)}</b><span>${esc(session.start)}-${esc(session.end)}</span></div>
          <div class="match-grid">
            ${sessionMatches.map((match) => renderMatchCard(match, refMap[match.id], scoreByMatch[match.id])).join('')}
          </div>
        </div>`;
      }).join('')}
    </section>
  `;
}

function renderMatchCard(match, refereeNames, scoreNotes) {
  const genderClass = match.gender === 'women' ? 'rose' : 'blue';
  return `
    <article class="match-card">
      <div class="match-top">
        <div class="match-location"><span class="badge ${genderClass}">${esc(match.genderLabel)}</span><b>${esc(match.zoneName)} · ${esc(match.venueName)}</b></div>
        <span>${esc(match.sessionName)}</span>
      </div>
      <div class="match-teams">
        <span>${esc(match.teamA.name)}</span><span class="vs">VS</span><span>${esc(match.teamB.name)}</span>
      </div>
      <div class="match-meta">
        <span class="badge">${esc(match.groupName)}</span>
        <span class="badge">${esc(match.start)}-${esc(match.end)}</span>
        ${match.teamA.seed ? '<span class="badge amber">A 种子</span>' : ''}
        ${match.teamB.seed ? '<span class="badge amber">B 种子</span>' : ''}
      </div>
      ${refereeNames?.length ? `<div class="match-refs">义务裁判：${refereeNames.map(esc).join('、')}</div>` : ''}
      ${scoreNotes?.length ? `<div class="match-refs" style="color:var(--amber)">评分来源：${scoreNotes.map((note) => esc(`周五跨赛区 · ${note.teamName} 第 ${note.nth} 次，累计 ${note.cumulativePoints ?? note.points} 分`)).join('；')}</div>` : ''}
    </article>
  `;
}

function showCandidateScores() {
  const schedule = state.project?.schedule;
  if (!schedule) return;
  const stats = (schedule.candidateStats?.length ? schedule.candidateStats : (schedule.candidateScores || []).map((score) => ({ score, maxDayLoad: null, fridayCrossCount: null })));
  const scores = stats.map((item) => item.score);
  const selection = schedule.refereeSelection || {};
  const selectedRank = selection.selectedRank || 1;
  const selectedIndex = Math.max(0, selectedRank - 1);
  const minScore = scores.length ? Math.min(...scores) : 0;
  openModal(`
    <div class="modal-head">
      <div><h3>50 套方案评分</h3><p>按得分由低到高排列（越低越优），当前采用第 ${selectedRank} 名方案。</p></div>
      <button class="modal-close" data-action="close-modal" aria-label="关闭">×</button>
    </div>
    <div class="modal-body">
      <table class="score-table">
        <thead><tr><th>排名</th><th>方案得分</th><th>相对最低分</th><th>周五跨赛区</th><th>单日最多</th><th>说明</th></tr></thead>
        <tbody>
          ${stats.map((item, index) => `<tr class="${index === selectedIndex ? 'top' : ''}">
            <td>#${index + 1}</td>
            <td><b>${item.score}</b></td>
            <td>${item.score === minScore ? '最低分' : `+${item.score - minScore}`}</td>
            <td>${item.fridayCrossCount === null ? '—' : `${item.fridayCrossCount} 次`}</td>
            <td>${item.maxDayLoad === null ? '—' : `${item.maxDayLoad} 场`}</td>
            <td>${index === selectedIndex ? '最终采用' : index < selectedIndex ? '裁判条件不满足' : '候选方案'}</td>
          </tr>`).join('')}
        </tbody>
      </table>
      <p class="modal-note">本次共生成 ${schedule.candidatesGenerated} 套不同的可行赛程。系统按评分由低向高尝试义务裁判安排：${selectedRank === 1 ? '最低分方案即可完成裁判安排。' : `前 ${selectedRank - 1} 套因裁判条件未通过，第 ${selectedRank} 套为当前可采用的最低分方案。`}评分规则：某队在周五到本队赛区之外比赛记 1 次，累计 n 次记 n×n×n×n 分；同分时依次比较周五跨赛区总次数与单日最密集场次。${(() => {
        const opt = schedule.optimization || {};
        return Number(opt.ilsAccepted || 0) > 0
          ? `本方案还对较优候选做了 ${opt.ilsRounds} 轮二次调整（扰动后重新搬迁 + 交换），接受 ${opt.ilsAccepted} 次改进，候选池最高分从 ${opt.scoreBefore} 分降到 ${opt.scoreAfter} 分。`
          : (opt.lowerBound != null
            ? (schedule.score <= opt.lowerBound
              ? `系统已算出评分的理论下界为 ${opt.lowerBound} 分，当前方案已达到该下界，分数无法再低。`
              : `系统已算出评分的理论下界为 ${opt.lowerBound} 分，当前方案 ${schedule.score} 分，已尽量接近。`)
            : '');
      })()}</p>
    </div>
    <div class="modal-foot"><button class="btn btn-primary" data-action="close-modal">关闭</button></div>
  `, { wide: true });
}

async function runReferees() {
  if (!state.project.schedule) {
    toast('请先生成赛程。', 'error');
    return;
  }
  showLoading('正在均衡分配义务裁判', '正在检查队伍当天赛区、同一时段冲突和执裁数量…');
  try {
    const data = await api('/api/referees', { project: state.project });
    state.project.referees = data.referees;
    saveProject();
    go('referees');
    toast(data.referees.fairness?.exact ? '义务裁判已完全均分。' : '义务裁判安排已生成。');
  } catch (error) {
    showFailureModal('义务裁判安排失败', error);
  } finally {
    hideLoading();
  }
}

function renderReferees() {
  const p = state.project;
  if (!p.schedule) {
    return lockedView('04 · 义务裁判', '义务裁判安排', '义务裁判需要基于已生成的赛程进行分配。', 'schedule', '先完成赛事安排');
  }
  if (!hasCurrentRefereeResult(p)) {
    const matchCount = p.schedule.matches.length;
    return `
      <div class="page-head">
        <div><p class="kicker">04 · 义务裁判</p><h3>每队出一名，双人执裁</h3><p>系统会为 ${matchCount} 场比赛各安排 2 名义务裁判，尽量让每支队伍的义务裁判执裁相同场次。</p></div>
        <div class="page-actions"><button class="btn btn-primary" data-action="run-referees">${icon('flag')} 开始安排义务裁判</button></div>
      </div>
      <section class="card"><div class="empty-state">
        <div class="empty-icon">${icon('flag')}</div>
        <h4>赛程已就绪</h4>
        <p>安排时会遵守：每队只有一个义务裁判，同一时段只能执裁一场；同一名裁判同一天只在一个赛区执裁，队伍在外区比赛时可在该外区执裁。</p>
        <div class="checklist">
          <div class="check-item"><i>✓</i><span>每场比赛安排 2 名义务裁判</span></div>
          <div class="check-item"><i>✓</i><span>义务裁判可跨性别组执裁</span></div>
          <div class="check-item"><i>✓</i><span>同一时段每名义务裁判最多执裁一场</span></div>
          <div class="check-item"><i>✓</i><span>队伍当天没有比赛时，其裁判只能留在本队赛区</span></div>
          <div class="check-item"><i>✓</i><span>同一队伍的义务裁判执裁数量尽量相同</span></div>
        </div>
        <div class="empty-actions"><button class="btn btn-primary" data-action="run-referees">生成义务裁判安排</button></div>
      </div></section>
    `;
  }

  const referees = p.referees;
  const fairness = referees.fairness || {};
  const loads = [...(referees.loads || [])].sort((a, b) => b.count - a.count || a.zoneName.localeCompare(b.zoneName) || a.teamName.localeCompare(b.teamName));
  const maxLoad = Math.max(1, ...loads.map((item) => item.count));
  const matchById = {};
  for (const match of p.schedule.matches) matchById[match.id] = match;
  if (state.filters.refereeZone !== 'all' && !p.zones.some((zone) => zone.id === state.filters.refereeZone)) state.filters.refereeZone = 'all';
  const zoneFilter = state.filters.refereeZone;
  const assignments = (referees.assignments || []).filter((item) => zoneFilter === 'all' || item.zoneId === zoneFilter);
  const dates = [...new Set(assignments.map((item) => item.date))].sort();
  return `
    <div class="page-head">
      <div><p class="kicker">04 · 义务裁判</p><h3>义务裁判安排已完成</h3><p>已为每场比赛安排两名义务裁判，并按队伍执裁场次进行均衡。</p></div>
      <div class="page-actions">
        <button class="btn btn-ghost" data-action="run-referees">重新安排</button>
        <button class="btn btn-teal" data-action="nav" data-view="export">下一步：导出 Excel ${icon('arrow')}</button>
      </div>
    </div>

    <section class="fairness-card">
      <div style="display:flex;justify-content:space-between;gap:16px;align-items:flex-start;flex-wrap:wrap">
        <div>
          <h4>${fairness.exact ? '义务裁判负荷完全均分' : fairness.equal ? '义务裁判负荷基本均衡' : '义务裁判负荷存在差异'}</h4>
          <p>${fairness.exact ? '每支队伍的义务裁判执裁场次完全相同。' : fairness.equal ? '每人执裁场次最多相差 1 场。' : '受当天赛区与时段限制，部分裁判无法继续平均分配。'}</p>
        </div>
        <span class="badge ${fairness.exact || fairness.equal ? 'teal' : 'amber'}">${fairness.exact ? '完全均分' : fairness.equal ? '相差 ≤ 1' : '需检查'}</span>
      </div>
      <div class="fairness-grid">
        <div class="fairness-item"><span>裁判人数</span><b>${fairness.refereeCount || 0}</b></div>
        <div class="fairness-item"><span>执裁总人次</span><b>${fairness.totalAssignments || 0}</b></div>
        <div class="fairness-item"><span>人均最少</span><b>${fairness.min || 0} 场</b></div>
        <div class="fairness-item"><span>人均最多</span><b>${fairness.max || 0} 场</b></div>
      </div>
    </section>

    ${referees.warnings?.length ? `<div class="warning-box" style="margin-top:14px">${referees.warnings.map(esc).join('<br>')}</div>` : ''}

    <div class="grid-2" style="margin-top:18px;align-items:start">
      <section class="card">
        <div class="card-head"><div><div class="section-title" style="margin-bottom:0"><h4>裁判执裁场次</h4></div><p class="small muted" style="margin:5px 0 0">按队伍显示其义务裁判累计执裁数量。</p></div></div>
        <div class="card-body"><div class="load-list">
          ${loads.map((load) => `
            <div class="load-row">
              <span class="load-name" title="${esc(load.teamName)} · ${esc(load.zoneName)}">${esc(load.teamName)}</span>
              <div class="load-bar"><span style="width:${Math.round((load.count / maxLoad) * 100)}%"></span></div>
              <span class="load-count">${load.count}</span>
            </div>
          `).join('')}
        </div></div>
      </section>

      <section class="card">
        <div class="card-head">
          <div><div class="section-title" style="margin-bottom:0"><h4>比赛执裁明细</h4></div><p class="small muted" style="margin:5px 0 0">每场比赛安排 2 名义务裁判。</p></div>
          <select class="select" style="width:auto;min-width:130px" data-filter="refereeZone">
            <option value="all">全部赛区</option>
            ${p.zones.map((zone) => `<option value="${esc(zone.id)}" ${zoneFilter === zone.id ? 'selected' : ''}>${esc(zone.name)}</option>`).join('')}
          </select>
        </div>
        <div class="card-body" style="max-height:720px;overflow:auto">
          ${dates.length ? dates.map((dateValue) => {
            const items = assignments.filter((item) => item.date === dateValue);
            return `<div style="margin-bottom:16px">
              <div class="session-label"><b>${esc(items[0]?.dateLabel || dateValue)}</b><span>${items.length} 场</span></div>
              <div class="referee-match-list">
                ${items.map((item) => {
                  const match = matchById[item.matchId];
                  return `<div class="referee-match">
                    <span class="referee-match-time">${esc(item.start)}-${esc(item.end)}<br>${esc(item.zoneName)} · ${esc(item.venueName)}</span>
                    <span class="referee-match-main"><b>${esc(item.teamA)} vs ${esc(item.teamB)}</b><small>${match ? esc(match.groupName) : ''}</small></span>
                    <span class="referee-names">${item.refereeNames.map((name) => `<span class="badge blue">${esc(name)}</span>`).join('')}</span>
                  </div>`;
                }).join('')}
              </div>
            </div>`;
          }).join('') : '<div class="empty-inline">该赛区没有比赛。</div>'}
        </div>
      </section>
    </div>
  `;
}

function exportReady() {
  const p = state.project;
  return Boolean(p?.draw && p?.schedule && hasCurrentRefereeResult(p));
}

function renderExport() {
  const p = state.project;
  if (!exportReady()) {
    const missing = !p.draw ? ['先完成抽签', 'draw'] : !p.schedule ? ['先生成赛程', 'schedule'] : ['先安排义务裁判', 'referees'];
    return `
      <div class="page-head"><div><p class="kicker">05 · Excel 导出</p><h3>导出前还需要完成前置步骤</h3><p>导出的表格会包含赛程、抽签结果和义务裁判统计。</p></div></div>
      <section class="card"><div class="empty-state">
        <div class="empty-icon">${icon('download')}</div>
        <h4>还不能导出</h4>
        <p>${esc(missing[0])}。完成全部编排后，这里会生成与样例版式一致的 Excel 表格。</p>
        <div class="empty-actions"><button class="btn btn-primary" data-action="nav" data-view="${missing[1]}">${esc(missing[0])}</button></div>
      </div></section>
    `;
  }
  const fileName = `${p.name}_赛事总表.xlsx`;
  const fairness = p.referees?.fairness || {};
  const selection = p.schedule.refereeSelection || {};
  const selectedRank = selection.selectedRank || 1;
  return `
    <div class="page-head">
      <div><p class="kicker">05 · Excel 导出</p><h3>全部编排已完成</h3><p>导出文件按样例保留“日期 → 时段 → 性别组 → 赛区 → 场地 → 对阵/裁判/比分”的结构，并附带可直接筛选的明细表。</p></div>
    </div>

    <section class="export-hero">
      <div>
        <h3>生成正式赛事总表</h3>
        <p>包含 ${p.schedule.matches.length} 场比赛、${fairness.refereeCount || p.referees.loads.length} 名义务裁判，裁判执裁场次范围为 ${fairness.min || 0}-${fairness.max || 0} 场。</p>
        <button class="btn btn-teal" data-action="export-excel">${icon('download')} 导出 Excel 表格</button>
      </div>
      <div class="file-preview">
        <div class="file-preview-head">
          <span class="file-icon">XLSX</span>
          <div><b>${esc(fileName)}</b><small>Excel 工作簿 · 4 个工作表</small></div>
        </div>
        <div class="sheet-list">
          <span>赛程表（按样例版式）</span>
          <span>赛程明细（横向列表）</span>
          <span>抽签结果</span>
          <span>义务裁判统计</span>
        </div>
      </div>
    </section>

    <div class="export-checklist">
      <div class="export-check"><b><span class="ok">✓</span> 赛程与比分栏</b><p>日期、时段、场地、队伍、义务裁判已填入，大局分和小局分留空供现场填写。</p></div>
      <div class="export-check"><b><span class="ok">✓</span> 抽签分组</b><p>按性别组列出 A/B 组队伍、赛区和种子权信息。</p></div>
      <div class="export-check"><b><span class="ok">✓</span> 裁判负荷</b><p>每个队伍的义务裁判执裁场次统计可直接用于核对。</p></div>
    </div>

    <div class="card" style="margin-top:18px"><div class="card-body" style="display:flex;align-items:center;gap:14px;flex-wrap:wrap">
      <span class="stat-icon" style="background:var(--blue-soft);color:var(--blue)">${icon('trophy')}</span>
      <div style="flex:1;min-width:240px"><b style="display:block;font-size:13px">当前采用方案：${p.schedule.score} 分（评分第 ${selectedRank}）</b><span class="small muted">共搜索 ${p.schedule.candidatesGenerated} 套可行方案；已按评分由低向高选取可完成义务裁判安排的最低分方案。</span></div>
      <button class="btn btn-dark" data-action="nav" data-view="schedule">回看赛程</button>
    </div></div>
  `;
}

async function exportExcel() {
  if (!exportReady()) {
    toast('请先完成全部编排。', 'error');
    return;
  }
  showLoading('正在生成 Excel 表格', '正在写入赛程表、抽签结果和裁判统计…');
  try {
    const response = await fetch('/api/export', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ project: state.project }),
    });
    if (!response.ok) {
      let data = {};
      try { data = await response.json(); } catch { /* ignore */ }
      const error = new Error(data.error || '导出失败');
      error.details = data.details || {};
      throw error;
    }
    const blob = await response.blob();
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement('a');
    anchor.href = url;
    anchor.download = `${state.project.name}_赛事总表.xlsx`;
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1500);
    toast('Excel 表格已生成并开始下载。');
  } catch (error) {
    showFailureModal('Excel 导出失败', error);
  } finally {
    hideLoading();
  }
}

function addSession(dateId) {
  const item = findDate(dateId);
  if (!item) return;
  const last = item.sessions[item.sessions.length - 1];
  let startMinutes = 19 * 60;
  if (last?.end) {
    const [hour, minute] = last.end.split(':').map(Number);
    startMinutes = hour * 60 + minute;
  }
  const endMinutes = Math.min(startMinutes + 90, 23 * 60 + 59);
  const format = (minutes) => `${String(Math.floor(minutes / 60)).padStart(2, '0')}:${String(minutes % 60).padStart(2, '0')}`;
  item.sessions.push({
    id: uid('session'),
    name: `第${item.sessions.length + 1}场`,
    start: format(startMinutes),
    end: format(endMinutes),
  });
  invalidateSchedule();
  saveProject();
  render();
  toast('已添加新场次。');
}

async function deleteZone(zoneId) {
  const zone = findZone(zoneId);
  if (!zone) return;
  const ok = await confirmDialog({ title: '删除赛区', message: `将删除“${zone.name}”及其全部队伍、场地。下游抽签和赛程也会被清空。`, confirmText: '确认删除', danger: true });
  if (!ok) return;
  state.project.zones = state.project.zones.filter((item) => item.id !== zoneId);
  invalidateDraw();
  saveProject();
  render();
  toast('赛区已删除。');
}

async function deleteDate(dateId) {
  const item = findDate(dateId);
  if (!item) return;
  const ok = await confirmDialog({ title: '删除比赛日期', message: `将删除“${item.label}”及其全部场次，已生成的赛程需要重新安排。`, confirmText: '确认删除', danger: true });
  if (!ok) return;
  state.project.dates = state.project.dates.filter((entry) => entry.id !== dateId);
  invalidateSchedule();
  saveProject();
  render();
  toast('比赛日期已删除。');
}

function handleClick(event) {
  if (event.target.matches('[data-modal-backdrop]')) {
    closeModal(true);
    return;
  }
  const target = event.target.closest('[data-action]');
  if (!target) return;
  const action = target.dataset.action;
  const zoneId = target.dataset.zone;
  const genderKey = target.dataset.gender;
  const dateId = target.dataset.date;
  const sessionId = target.dataset.session;
  const teamId = target.dataset.team;
  const venueId = target.dataset.venue;

  switch (action) {
    case 'nav':
      go(target.dataset.view);
      break;
    case 'close-modal':
      closeModal(true);
      break;
    case 'skip-setup':
      closeModal();
      break;
    case 'add-zone':
      openZoneModal();
      break;
    case 'add-date':
      openDateModal();
      break;
    case 'batch-add-date':
      openBatchDateModal();
      break;
    case 'add-session':
      addSession(dateId);
      break;
    case 'add-team':
      openTeamModal(zoneId, genderKey);
      break;
    case 'edit-team':
      openTeamModal(zoneId, genderKey, teamId);
      break;
    case 'add-venue':
      openVenueModal(zoneId, genderKey);
      break;
    case 'edit-venue':
      openVenueModal(zoneId, genderKey, venueId);
      break;
    case 'delete-zone':
      deleteZone(zoneId);
      break;
    case 'delete-date':
      deleteDate(dateId);
      break;
    case 'delete-session': {
      const item = findDate(dateId);
      if (!item) break;
      if (item.sessions.length <= 1) {
        toast('每个比赛日期至少保留一个场次。', 'error');
        break;
      }
      item.sessions = item.sessions.filter((entry) => entry.id !== sessionId);
      invalidateSchedule();
      saveProject();
      render();
      toast('场次已删除。');
      break;
    }
    case 'delete-team': {
      const zone = findZone(zoneId);
      if (!zone) break;
      zone.teams[genderKey] = (zone.teams[genderKey] || []).filter((team) => team.id !== teamId);
      invalidateDraw();
      saveProject();
      render();
      toast('队伍已删除。');
      break;
    }
    case 'delete-venue': {
      const zone = findZone(zoneId);
      if (!zone) break;
      zone.venues[genderKey] = (zone.venues[genderKey] || []).filter((venue) => venue.id !== venueId);
      invalidateSchedule();
      saveProject();
      render();
      toast('场地已删除。');
      break;
    }
    case 'draw':
      runDraw();
      break;
    case 'swap-team':
      openSwapTeamModal(genderKey, target.dataset.group, teamId);
      break;
    case 'confirm-swap': {
      const ok = swapDrawTeams(genderKey, target.dataset.group, teamId, target.dataset.targetGroup, target.dataset.targetTeam);
      closeModal();
      if (ok) {
        render();
        toast('抽签结果已调整，请重新生成赛程与义务裁判。');
      } else {
        toast('交换失败，请刷新后重试。', 'error');
      }
      break;
    }
    case 'open-schedule-modal':
      openScheduleModal();
      break;
    case 'show-candidates':
      showCandidateScores();
      break;
    case 'run-referees':
      runReferees();
      break;
    case 'export-excel':
      exportExcel();
      break;
    default:
      break;
  }
}

function handleChange(event) {
  const target = event.target.closest('[data-filter]');
  if (target) {
    state.filters[target.dataset.filter] = target.value;
    render();
    return;
  }
  const field = event.target.closest('[data-edit]');
  if (!field || !state.project) return;
  const edit = field.dataset.edit;
  const dateId = field.dataset.date;
  const sessionId = field.dataset.session;
  const zoneId = field.dataset.zone;
  if (edit === 'zone-name') {
    const zone = findZone(zoneId);
    if (!zone) return;
    zone.name = field.value.trim() || '未命名赛区';
    saveProject();
    renderNav();
    return;
  }
  if (edit === 'date-value') {
    const item = findDate(dateId);
    if (!item) return;
    item.date = field.value;
    item.label = dateLabelFromISO(field.value);
    state.project.dates.sort((a, b) => a.date.localeCompare(b.date));
    invalidateSchedule();
    saveProject();
    render();
    toast('比赛日期已更新，赛程需要重新生成。');
    return;
  }
  if (edit.startsWith('session-')) {
    const item = findDate(dateId);
    const session = item?.sessions.find((entry) => entry.id === sessionId);
    if (!session) return;
    if (edit === 'session-name') session.name = field.value.trim() || '未命名场次';
    if (edit === 'session-start') session.start = field.value;
    if (edit === 'session-end') session.end = field.value;
    invalidateSchedule();
    saveProject();
    return;
  }
}

init();
