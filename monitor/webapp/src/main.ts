import { renderMap, type MapData } from './fault-map.js';
import {
  devices,
  inspectionText,
  lightText,
  time,
  span,
  title,
  value,
  tools,
  runTool,
  localReply,
  intent,
  type Answer,
  type Assessment,
  type Context,
  type Fault,
  type Issue,
  type Host,
  type Status,
  type Ticket,
  type Tool,
  type Output,
  type Sample,
} from './evidence.js';
type Page = 'watch' | 'chat' | 'cases' | 'settings';
type Panel = 'context' | 'tools' | 'knowledge' | 'evidence' | 'archive';
type Turn = {
  liveAt?: number;
  assessment?: Assessment;
  q: string;
  answer: string;
  refs: string[];
  sources?: Record<string, string>;
  tool?: Tool;
  result?: Output;
  groups?: Issue[];
  from: string;
  detailed?: boolean;
  showChecks?: boolean;
  reason?: string;
  faults?: Fault[];
};
type Session = { id: string; start: number; title: string; turns: Turn[]; pins: string[]; ticket?: string };
type Provider = {
  model: string;
  endpoint: string;
  allow_data_send: boolean;
  auto: boolean;
  key_configured: boolean;
  enabled: boolean;
};
const el = <E extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as E;
const h = (v: unknown) =>
  String(v ?? '').replace(
    /[&<>"']/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!,
  );
const paths: Record<string, string> = {
  watch: 'M2 12h5l3-8 4 16 3-8h5',
  chat: 'M20 11a8 8 0 0 1-8 8H9l-6 3 2-6a8 8 0 1 1 15-5Z',
  cases: 'M5 4h14v17H5zM9 2h6v4H9zM8 11h8M8 15h6',
  settings: 'M4 6h16M4 12h16M4 18h16M8 4v4m8 2v4M9 16v4',
  context: 'm12 3 9 5-9 5-9-5zM3 12l9 5 9-5M3 16l9 5 9-5',
  knowledge: 'M3 5q5-2 9 1 4-3 9-1v15q-5-2-9 0-4-2-9 0zM12 6v14',
  tools: 'M4 8h16v12H4zM9 8V5h6v3M4 13h16m-8-2v4',
  arrow: 'M12 20V4M5 11l7-7 7 7',
  add: 'M12 5v14M5 12h14',
  refresh: 'M20 10a8 8 0 1 0-2 8M20 4v6h-6',
  side: 'M3 4h18v16H3zM14 4v16',
  down: 'm7 10 5 5 5-5',
  read: 'M3 4h18v13H3zM7 21h10m-5-4v4',
  trend: 'M3 3v17h18M6 14l5-6 4 4 6-8',
  trigger: 'M3 18h4V6h9v12h5',
  history: 'M4 10a8 8 0 1 1 1 7M4 4v6h6m2-3v6l3 2',
  light: 'M3 17h4l2-7 2 8 3-15 2 14h5',
  next: 'M4 12h16m-6-6 6 6-6 6',
  back: 'M20 12H4m6-6-6 6 6 6',
  close: 'M6 6l12 12M18 6 6 18',
  pin: 'M5 15 15 5a3 3 0 0 1 4 4L8 20a5 5 0 0 1-7-7L12 2M5 15a1.5 1.5 0 0 0 2 2l9-9',
  ok: 'm4 12 5 5L20 6',
  export: 'M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5',
};
const icon = (key: string) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${paths[key]}"/></svg>`;
const btn = (action: string, name: string, i = '', cls = '') =>
  `<button type="button" class="${cls}" data-act="${h(action)}" aria-label="${h(name)}">${i ? icon(i) : ''}<span>${h(name)}</span></button>`;
const logo = `<svg class="logo" viewBox="0 0 36 36" aria-hidden="true"><path d="M3 19h6l3-10 4 19 5-25 4 25 3-9h5"/></svg>`;
const labels = { watch: '值守', chat: '与 S2 沟通', cases: '调查工单', settings: '模型设置' };
const states: Record<string, string> = {
  open: '待检查',
  review: '待复核',
  recovered: '已恢复',
  closed: '已关闭',
};
const row = (label: string, x: unknown) => `<div class="pair"><span>${h(label)}</span><b>${h(x)}</b></div>`;
const err = (e: unknown) => (e instanceof Error ? e.message : String(e));
async function api<T>(path: string, body?: unknown): Promise<T> {
  const res = await fetch('/v1/' + path, {
    headers: { 'X-Libs-Monitor': 'local', ...(body ? { 'Content-Type': 'application/json' } : {}) },
    method: body ? 'POST' : 'GET',
    body: body ? JSON.stringify(body) : undefined,
    signal: AbortSignal.timeout(body ? 95000 : 12000),
  });
  if (!res.ok) throw Error((await res.text()) || `服务响应 ${res.status}`);
  return res.json();
}
function readable(text: string) {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return text;
  }
}
function ranked(items: Fault[]) {
  return items
    .slice(0, 3)
    .map(
      (f, i) =>
        `<details class="candidate"><summary><b>0${i + 1}</b>${h(f.location)}${icon('down')}</summary><p>${h(f.cause)}</p><p>核查：${h(f.check)}</p>${btn('map:' + f.id, '查看定位图', 'context', 'small')}${btn('pin:fault:' + f.id, '加入上下文', 'pin', 'small')}</details>`,
    )
    .join('');
}
function graph(series: [number, number][] | undefined, start: number) {
  if (!series?.length) return '';
  const max = Math.max(120, ...series.map((a) => a[1]));
  const y = (v: number) => 100 - (90 * v) / max,
    x = (t: number) => 35 + (350 * (t - start)) / 1800;
  return `<svg class="chart" viewBox="0 0 400 125" role="img" aria-label="每分钟最低相对强度">${[0, 60, 100].map((v) => `<text x="2" y="${y(v) + 3}">${v}%</text><path class="grid g${v}" d="M35 ${y(v)}h350"/>`).join('')}${series.map(([t, v], i) => `${i && t - series[i - 1][0] < 110 ? `<path d="M${x(series[i - 1][0])} ${y(series[i - 1][1])}L${x(t)} ${y(v)}"/>` : ''}<circle cx="${x(t)}" cy="${y(v)}" r="2.5"><title>${time(t)} · ${value(v, '%')}</title></circle>`).join('')}<text x="35" y="119">${time(start)}</text><text x="355" y="119">${time(start + 1800)}</text></svg>`;
}
class Workspace {
  page: Page = 'watch';
  panel: Panel = 'context';
  selected = 0;
  stamp = 0;
  status?: Status;
  host?: Host;
  ctx?: Context;
  history: number[] = [];
  cases: Ticket[] = [];
  library: Fault[] = [];
  mapData?: MapData;
  autoMap = location.hash.startsWith('#map');
  threads: Session[] = [];
  current?: Session;
  provider?: Provider;
  caseId = '';
  search = '';
  pins: string[] = [];
  evidence = '';
  src = '';
  busy = false;
  loading = false;
  connected = false;
  epoch = 0;
  station = '';
  modelBusy = false;
  constructor() {
    el('app').innerHTML =
      `<aside id="rail"></aside><main><header id="bar"></header><div id="error" hidden role="alert"></div><div id="desk"><section id="center"><div id="feed"></div><footer id="composer"></footer></section><aside id="panel"></aside></div></main><dialog id="dialog"></dialog><dialog id="map" aria-label="故障定位图谱"></dialog><div id="toast" hidden role="status"></div>`;
    document.addEventListener('click', (e) => {
      const a = (e.target as HTMLElement).closest<HTMLElement>('[data-act]')?.dataset.act;
      if (a) void this.action(a).catch((e) => this.toast(err(e)));
    });
    document.addEventListener('change', (e) => {
      const t = e.target as HTMLSelectElement;
      if (t.id === 'window') this.choose(Number(t.value));
    });
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.shiftKey && !e.isComposing && (e.target as HTMLElement).id === 'question') {
        e.preventDefault();
        void this.action('send').catch((x) => this.toast(err(x)));
      }
    });
    if (location.hash === '#chat') this.page = 'chat';
    if (location.hash === '#tools') this.panel = 'tools';
    this.draw();
    void this.refresh();
    setInterval(() => {
      if (!this.loading) void this.refresh();
    }, 15000);
  }
  toastTimer = 0;
  toast(msg: string) {
    el('toast').textContent = msg;
    el('toast').hidden = false;
    clearTimeout(this.toastTimer);
    this.toastTimer = window.setTimeout(() => (el('toast').hidden = true), 4500);
  }
  openMap(focus = '') {
    if (!this.mapData?.routes?.length) return this.toast('正在读取故障关系，请稍后刷新');
    const dlg = el<HTMLDialogElement>('map');
    const stamp = this.stamp;
    renderMap(dlg, this.mapData, this.ctx, this.periodLabel, focus, (id) => {
      dlg.close();
      if (stamp !== this.stamp) return this.toast('回传时段已更新，请重新选择所需证据');
      void this.action('pin:fault:' + id);
    });
    dlg.showModal();
  }
  get periodLabel() {
    if (!this.status?.live) return span(this.stamp);
    return this.status.fresh
      ? `采样 ${time(this.sample?.at, true)}`
      : this.status.sample_at
        ? `已过期 · 上次采样 ${time(this.status.sample_at, true)}`
        : '等待设备快照';
  }
  get sample() {
    return this.status?.report?.latest;
  }
  get sessionKey() {
    return `libs:chat:${this.station}`;
  }
  save() {
    try {
      localStorage.setItem(this.sessionKey, JSON.stringify(this.threads.slice(0, 30)));
    } catch {
      this.toast('本地存储空间不足，本次会话仅暂存在窗口中。');
    }
  }
  get live() {
    return !this.selected && this.host?.fresh && (!this.status?.live || this.host.at === this.sample?.at)
      ? this.host.alert
      : undefined;
  }
  get groups() {
    return this.status?.cloud?.investigations ?? this.ctx?.investigations ?? [];
  }
  async refresh(force = false) {
    const id = ++this.epoch;
    this.loading = true;
    const t = this.selected;
    try {
      const [s, host, list, cs] = await Promise.all([
        api<Status>('status' + (t ? `?start=${t}` : '?current=1')),
        api<Host>('ipc'),
        api<{ windows: number[] }>('history'),
        api<{ items: Ticket[] }>('cases'),
      ]);
      if (id !== this.epoch) return;
      const start = s.live ? (s.report?.latest.at ?? 0) : s.preview ? 0 : (s.report?.start ?? 0);
      const changed =
        start !== this.stamp || !this.ctx || force || this.status?.cloud?.model !== s.cloud?.model;
      const [ctx, kb] = await Promise.all([
        start && changed ? api<Context>(`context?${s.live ? 'live_at' : 'start'}=${start}`) : this.ctx,
        this.library.length ? null : api<MapData>('knowledge'),
      ]);
      if (id !== this.epoch) return;
      if (s.live && start && ctx?.frame_id !== s.report?.id) throw Error('设备快照已更新，请刷新后重试');
      if (!this.station) {
        this.station = s.station;
        try {
          this.threads = JSON.parse(localStorage.getItem(this.sessionKey) ?? '[]');
        } catch {
          this.threads = [];
        }
      }
      if (host.alert && !this.host?.alert) {
        (
          window as Window & { chrome?: { webview?: { postMessage: (s: string) => void } } }
        ).chrome?.webview?.postMessage('weak');
        this.toast('弱光告警 · 打开值守查看排查位置');
      }
      const updated = JSON.stringify(this.cases) !== JSON.stringify(cs.items);
      this.status = s;
      this.host = host;
      this.history = list.windows;
      this.ctx = start ? ctx : undefined;
      this.stamp = start;
      this.cases = cs.items;
      if (kb) {
        this.library = kb.faults;
        this.mapData = kb;
      }
      if (this.autoMap) {
        this.autoMap = false;
        this.openMap(location.hash.split('=')[1] ?? '');
      }
      this.connected = true;
      el('error').hidden = true;
      this.shell();
      if (
        (this.page === 'watch' &&
          (changed || updated || this.live || !el('feed').querySelector('.timeline[open]'))) ||
        (this.page === 'chat' && changed) ||
        (this.page === 'cases' && (updated || force))
      )
        this.content();
      if (changed || this.panel === 'context') this.side();
      if (changed && !el('question')?.matches(':focus')) this.compose();
    } catch (e) {
      if (id !== this.epoch) return;
      this.connected = false;
      el('error').hidden = false;
      if (this.status?.live) {
        this.status = { ...this.status, fresh: false, report: undefined };
        this.ctx = undefined;
        this.host = undefined;
        this.stamp = 0;
        if (this.page === 'watch') this.content();
        if (this.panel === 'context') this.side();
      }
      el('error').textContent = '当前读取失败，请刷新。' + err(e);
      this.shell();
    } finally {
      if (id === this.epoch) {
        this.loading = false;
        this.ready();
      }
    }
  }
  ready() {
    for (const b of document.querySelectorAll<HTMLButtonElement>(
      '[data-act="send"],[data-act^="tool:"],[data-act="review"],[data-act="open-case"]',
    ))
      b.disabled = this.busy || this.loading || !this.connected || !this.stamp;
  }
  choose(t: number, session?: Session) {
    if (el('question')) el<HTMLTextAreaElement>('question').value = '';
    this.selected = t;
    this.current = session;
    this.pins = session?.pins.slice() ?? [];
    this.panel = 'context';
    this.ctx = undefined;
    this.stamp = 0;
    this.status = undefined;
    this.page = session ? 'chat' : 'watch';
    this.draw();
    void this.refresh(true);
  }
  shell() {
    const count = this.cases.filter((c) => c.state !== 'closed').length;
    el('rail').innerHTML =
      `<div class="brand">${logo}<b>LIBS<span>·</span>DX</b></div>${btn('new', '新建对话', 'add', 'new')}<nav>${btn('page:watch', '值守', 'watch', this.page === 'watch' ? 'active' : '')}${btn('page:cases', '调查工单' + (count ? `  ·  ${count}` : ''), 'cases', this.page === 'cases' ? 'active' : '')}</nav><div class="caption">最近会话</div><div class="recent">${this.threads.map((c) => btn('session:' + c.id, c.title, 'chat', this.current?.id === c.id ? 'active' : '')).join('') || '<small>发起对话后保存在这里</small>'}</div><div class="bottom">${btn('page:settings', '模型设置', 'settings', this.page === 'settings' ? 'active' : '')}<div class="station"><i class="dot ${this.connected && this.host?.fresh ? '' : 'offline'}"></i><div><b>${h(this.station || '连接中')}</b><small>${this.connected ? (this.host?.fresh ? '工控机在线' : '心跳待核') : '服务未连接'} · ${time(this.host?.at)}</small></div></div></div>`;
    const options = [...new Set([...(this.selected ? [this.selected] : []), ...this.history])].sort(
      (a, b) => b - a,
    );
    el('bar').innerHTML =
      `${btn('menu', '导航', 'side', 'icon mobile')}<strong>${h(this.page === 'chat' ? (this.current?.title ?? '新对话') : labels[this.page])}</strong><span class="tag">${this.page === 'watch' ? '常驻层' : this.page === 'chat' ? '沟通层' : 'LIBS-DX'}</span><div class="grow"></div><select id="window" aria-label="选择观测时段"><option value="0">当前设备状态</option>${options.map((t) => `<option value="${t}" ${this.selected === t ? 'selected' : ''}>${span(t)}</option>`).join('')}</select>${btn('refresh', '刷新', 'refresh', 'icon')}${btn('toggle', '设备上下文', 'side', 'icon')}`;
  }
  draw() {
    this.shell();
    this.content();
    this.side();
    this.compose();
    this.ready();
  }
  compose() {
    const c = el('composer');
    const old = el<HTMLTextAreaElement>('question')?.value ?? '';
    c.hidden = this.page === 'cases' || this.page === 'settings';
    if (c.hidden) {
      c.innerHTML = '';
      return;
    }
    c.innerHTML = `<div class="inputBox"><div class="chips">${this.pins.map((k) => btn('remove:' + k, this.refName(k), 'close', 'chip')).join('')}</div><textarea rows="2" maxlength="900" id="question" aria-label="向仪器智能体提问" placeholder="询问设备状态，或描述现场遇到的问题…"></textarea><div class="toolbar">${btn('side:tools', '工具箱', 'tools')}${btn('side:knowledge', '添加资料', 'pin')}<div class="grow"></div><small>${this.status?.cloud_enabled ? 'S2 · 模型分析' : '本地诊断'}${this.busy ? ' · 正在查证' : ''}</small>${btn('send', '发送', 'arrow', 'send icon')}</div></div>`;
    el<HTMLTextAreaElement>('question').value = old;
    this.ready();
  }
  refName(k: string) {
    return k.startsWith('fault:')
      ? (this.library.find((f) => k === 'fault:' + f.id)?.location ?? k)
      : title(k);
  }
  refs(ids: string[], turn = -1) {
    return `<div class="chips">${ids.map((k) => btn(`cite:${turn}:${k}`, this.refName(k), 'context', 'chip')).join('')}</div>`;
  }
  group(g: Issue) {
    return `<article class="issue"><div class="line"><b>${h(g.title)}</b><small>${g.recovered ? '已恢复' : g.confirmed ? '已确认现象' : '待核实'} · ${time(g.at)}</small></div><details><summary>查看依据</summary><pre>${h(readable(g.basis ?? ''))}</pre></details><small>Top 3 核查位置 · ${g.source === 'model' ? '模型排序' : '本地规则'}</small>${ranked(g.top3)}</article>`;
  }
  turnBody(m: Turn, i: number) {
    const paragraphs = [
      ...new Set(
        m.answer
          .split(/\n\n+/)
          .map((x) => x.trim())
          .filter(Boolean),
      ),
    ];
    if (!m.detailed && !m.showChecks && paragraphs.length && paragraphs[0].length > 95) {
      const end = paragraphs[0].search(/[。！？]/);
      if (end > 0 && end + 1 < paragraphs[0].length)
        paragraphs.splice(0, 1, paragraphs[0].slice(0, end + 1), paragraphs[0].slice(end + 1).trim());
    }
    const brief = !m.detailed && !m.showChecks && paragraphs.length > 1;
    const main = brief ? paragraphs[0] : paragraphs.join('\n\n');
    const extra = brief
      ? `<details class="more"><summary>展开说明</summary><p>${h(paragraphs.slice(1).join('\n\n'))}</p></details>`
      : '';
    const result = m.result;
    const tool =
      result && m.tool && (!m.answer || result.series)
        ? `<details class="call" ${!m.answer ? 'open' : ''}><summary>${icon(m.tool)} ${h(tools[m.tool].name)} ${icon('down')}</summary>${m.answer.includes(result.text) ? '' : `<p>${h(result.text)}</p>`}${graph(result.series, m.liveAt ? Math.floor(m.liveAt / 1800) * 1800 : this.current!.start)}</details>`
        : '';
    const candidates = m.groups?.length
      ? m.groups.map((g) => this.group(g)).join('')
      : m.faults?.length
        ? ranked(m.faults)
        : '';
    const checks = candidates
      ? `<details class="more" ${m.showChecks ? 'open' : ''}><summary>${m.groups?.length ? '查看异常与核查位置' : '查看可能原因和核查方法'}</summary>${candidates}</details>`
      : '';
    const a = m.assessment;
    const verify = a
      ? `<details class="more reasoning"><summary>如何验证这个判断</summary>
      ${m.answer.includes(a.boundary) ? '' : `<p>${h(a.boundary)}</p>`}
      ${m.answer.includes(a.next) ? '' : `<p>${h(a.next)}</p>`}
      ${m.answer.includes(a.discriminate) ? '' : `<p>${h(a.discriminate)}</p>`}
      <div class="actions">${btn('map:' + a.route, '查故障图谱', 'context', 'small')}${btn('check-case:' + i, '带着核查项建单', 'cases', 'small')}</div></details>`
      : '';
    const evidence =
      m.refs.length || m.reason
        ? `<details class="more evidence"><summary>查看依据${m.refs.length ? ' · ' + m.refs.length : ''}</summary>${this.refs(m.refs, i)}${m.reason ? `<small>${h(m.reason)}</small>` : ''}</details>`
        : '';
    return `${main ? `<p class="response">${h(main)}</p>` : ''}${extra}${verify}${tool}${checks}${evidence}`;
  }
  reviewBody(a: Answer) {
    if (!a.paragraphs?.length) return '';
    const detail = a.paragraphs.map((p) => `<p>${h(p.text)}</p>${this.refs(p.cites)}`).join('');
    if (!a.style) return `<details class="more"><summary>查看历史模型复核</summary>${detail}</details>`;
    const report = this.status?.report;
    const missing = report?.issues['intensity.INCOMPLETE'];
    const quiet =
      report?.state === 'pending' &&
      missing &&
      !missing.recovered &&
      Object.entries(report.issues).every(([key, i]) => key === 'intensity.INCOMPLETE' || i.recovered);
    if (quiet && report.latest.diagnostics?.intensity?.state === 'idle' && !this.live) {
      const entries = this.ctx?.events ?? [];
      const recovered = report.issues['ipc.SOURCE']?.recovered;
      const failures =
        recovered && entries.length
          ? `${entries.map((e) => time(e.at)).join('、')} 业务接口读取失败，随后已恢复。`
          : '';
      return `<div class="entry"><span class="avatar">${icon('watch')}</span><div><div class="by">值守摘要</div><p>${h(failures)}末次采样没有新光谱，暂时无法判断强度。</p><details class="more"><summary>查看模型复核与依据</summary>${detail}</details></div></div>`;
    }
    const first = a.paragraphs[0];
    return `<div class="entry"><span class="avatar purple">S2</span><div><div class="by">模型复核</div><p>${h(first.text)}</p><details class="more"><summary>查看依据与补充说明</summary>${this.refs(first.cites)}${a.paragraphs
      .slice(1)
      .map((p) => `<p>${h(p.text)}</p>${this.refs(p.cites)}`)
      .join('')}</details></div></div>`;
  }
  watchIssues(groups: Issue[], other: [string, { title: string; detail: string; recovered: boolean }][]) {
    const important = groups.filter((g) => !g.recovered);
    const archived = groups.filter((g) => g.recovered);
    const secondary = [
      ...archived.map((g) => this.group(g)),
      ...other.map(
        ([key, x]) =>
          `<article class="issue"><b>${h(key === 'intensity.INCOMPLETE' ? '光谱强度数据不足' : x.title)}</b> · ${x.recovered ? '已恢复' : '待核查'}<p>${h(x.detail)}</p></article>`,
      ),
    ];
    return (
      important.map((g) => this.group(g)).join('') +
      (secondary.length
        ? `<details class="more timeline"><summary>${icon('history')} 已恢复与数据不足记录 · ${secondary.length}${icon('down')}</summary>${secondary.join('')}</details>`
        : '')
    );
  }
  content() {
    const feed = el('feed');
    const s = this.status,
      r = s?.report,
      v = this.sample;
    const anchor = feed.scrollTop;
    const expanded = Array.from(feed.querySelectorAll<HTMLDetailsElement>('details[open]')).map(
      (x) => x.querySelector('summary')?.textContent,
    );
    if (this.page === 'watch') {
      const groups = this.groups;
      const good = r?.state === 'normal' && !this.live && (s?.live || s?.link.state !== 'overdue');
      const seen = new Set(groups.map((g) => g.issue));
      const other = Object.entries(r?.issues ?? {}).filter(([k]) => !seen.has(k));
      const light =
        s?.live || this.selected || !this.host?.fresh
          ? v?.diagnostics?.intensity
          : (this.host.ipc?.intensity ?? v?.diagnostics?.intensity);
      const summary =
        s?.live && !s.fresh
          ? s.sample_at
            ? '当前快照已过期'
            : '等待本机状态更新'
          : this.live
            ? '检测到光谱强度偏弱'
            : !r
              ? '等待仪器回传'
              : !s?.live && s?.link.state === 'overdue'
                ? '回传已逾期'
                : s?.preview
                  ? '已收到接入预览'
                  : good
                    ? '监测项未见异常'
                    : r.state === 'pending' &&
                        r.issues['intensity.INCOMPLETE'] &&
                        !r.issues['intensity.INCOMPLETE'].recovered &&
                        Object.values(r.issues).filter((i) => !i.recovered).length === 1
                      ? '光谱强度待复核'
                      : r.summary.split('。')[0];
      const hist = this.ctx?.records.find((x) => x.id === 'history');
      const entries: { start: number; missing?: boolean; samples: number; issues: string[] }[] = hist
        ? JSON.parse(hist.text)
        : [];
      feed.innerHTML = `<div class="watch"><div class="period"><i></i>${s?.live ? '当前设备状态' : '历史回看'}  ·  ${this.periodLabel}<i></i></div><article class="decision ${good ? '' : 'warn'}"><div class="line"><span class="badge">${icon(good ? 'ok' : 'watch')}</span><div><small>整机值守</small><h2>${h(summary)}</h2></div></div><div class="decision-meta"><span>${s?.live ? '每分钟采样 · ' + time(v?.at) : `已收快照 <b>${r?.samples ?? 0} / 30</b>`}</span><span>异常记录 <b>${Object.keys(r?.issues ?? {}).length}</b></span><span>${this.selected ? '时段末次' : '最近'}强度 <b>${h(lightText(light))}</b></span></div></article>
 ${s?.live ? `<article class="issue"><div class="line"><b>${h(inspectionText(v))}</b><small>${v?.measurement?.running === true ? '正在采集' : v?.measurement?.running === false ? '未在采集' : '采集未知'}</small></div>${v?.status?.inspection?.setup_missing ? `<small>待配置：${h(v.status.inspection.setup_missing)}</small>` : ''}${v?.errors?.length ? '<p>本次有读取失败，缺项不沿用历史值。</p>' : ''}${v ? this.refs(['inspection', 'laser', 'motor', 'rangefinder']) : ''}</article>` : ''}
 ${this.live ? `<small class="liveLabel">实时心跳 · ${time(this.host?.at, true)} · 当前告警与归档分开</small>${this.group(this.live)}` : ''}${this.watchIssues(groups, other)}
 ${r && !s?.cloud?.style ? `<div class="entry"><span class="avatar">${icon('watch')}</span><div><div class="by">值守 <time>${time(v?.at)}</time></div><p>${s?.live ? '最新设备回读：' : s?.preview ? '首条预览尚未归档。' : `已核对 ${r.samples} 条快照。`} ${v?.status?.gate?.allowed === true ? '测量门禁已放行' : v?.status?.gate?.allowed === false ? '测量条件未满足' : '门禁状态未知'}，${v?.measurement?.running === false ? '未在采集' : v?.measurement?.running === true ? '正在采集' : '采集状态未知'}。${v?.diagnostics?.air_conditioner?.temperature_c != null ? `柜内温度 ${value(v.diagnostics.air_conditioner.temperature_c, ' ℃')}。` : ''}</p>${this.refs(['gate', 'measurement', 'air_conditioner'])}</div></div>` : ''}
 ${s?.cloud ? this.reviewBody(s.cloud) : ''}
 ${this.cases
   .filter((c) => c.start === this.stamp)
   .map((c) => btn('case:' + c.id, `${c.id} · ${c.title} · ${states[c.state]}`, 'cases', 'entryLink'))
   .join('')}
 ${entries.length ? `<details class="timeline"><summary>${icon('history')} 值守记录 <small>前 3 小时</small>${icon('down')}</summary>${entries.map((w) => (w.missing ? `<small>${span(w.start)} · 缺帧</small>` : btn('jump:' + w.start, `${span(w.start)}　${w.samples} 条快照 · ${w.issues.length} 项异常`, 'next'))).join('')}</details>` : ''}
 ${this.ctx?.signals?.some((s) => s.route === 'humidity') ? `<div class="fm-watch">${btn('map:humidity', '湿度读数持续为零 · 查看核查路径', 'next', 'small')}</div>` : ''}
 <div class="actions">${btn('map', '故障图谱', 'context')}${s?.live ? (this.history.length ? btn('jump:' + this.history[0], '最近半小时报告', 'history') : '') : btn('open-case', '建立调查', 'add')}${s?.live ? '' : s?.cloud_enabled ? btn('review', this.modelBusy ? '复核中…' : '模型复核', 'watch') : btn('page:settings', '设置模型', 'settings')}</div>
 ${this.stamp ? `<div class="quick"><small>继续查证</small><div>${btn('tool:trigger', '触发链路', 'trigger')}${btn('tool:trend', '参数趋势', 'trend')}${btn('tool:history', '历史对比', 'history')}</div></div>` : ''}</div>`;
      for (const d of feed.querySelectorAll<HTMLDetailsElement>('details')) {
        if (expanded.includes(d.querySelector('summary')?.textContent)) d.open = true;
      }
      feed.scrollTop = anchor;
    } else if (this.page === 'chat') {
      feed.innerHTML = `<div class="conversation">${this.current?.turns.length ? this.current.turns.map((m, i) => `<div class="turn"><div class="user">${h(m.q)}</div><div class="entry"><span class="avatar purple">${icon('watch')}</span><div><div class="by">${h(m.from)} <time>${m.liveAt ? time(m.liveAt, true) : span(this.current?.start)}</time></div>${this.turnBody(m, i)}</div></div></div>`).join('') : `<div class="welcome">${logo}<h2>要查证什么问题？</h2><p>${this.periodLabel} · ${h(this.station)}</p>${[s?.live ? '现在设备状态如何？' : '这段时间整机状态如何？', '光谱强度偏弱，应该先查哪里？', '帮我核对触发、采集和停机记录'].map((q, i) => btn('ask:' + q, q, ['read', 'light', 'trigger'][i])).join('')}</div>`}${this.busy ? '<div class="waiting">正在核对本帧与历史记录…</div>' : ''}${this.current?.turns.length ? `<div class="actions">${btn('open-case', '转为调查工单', 'cases')}${btn('export-chat', '导出会话', 'export')}</div>` : ''}</div>`;
      feed.scrollTop = feed.scrollHeight;
    } else if (this.page === 'cases') {
      const c = this.cases.find((x) => x.id === this.caseId);
      feed.innerHTML = `<div class="workspace"><div class="line"><h2>${c ? h(c.title) : '调查工单'}</h2>${c ? btn('page:cases', '返回列表', 'back') : btn('open-case', '新建调查', 'add', 'primary')}</div>${c ? `<small>${h(c.id)} · ${states[c.state]} · ${span(c.start)}</small><div class="actions">${btn('jump:' + c.start, '回看原帧', 'history')}${btn('discuss:' + c.id, '带入对话', 'chat')}</div>${c.updates.map((u) => `<article class="note"><small>${time(u.at, true)} · ${u.action === 'close' ? '关闭说明' : '现场记录'}</small><p>${h(u.note)}</p></article>`).join('') || '<p>等待工程师回传核查结果。</p>'}${c.state !== 'closed' ? `<div class="actions">${btn('note', '记录核查', 'add', 'primary')}${btn('close', '关闭工单', 'ok')}</div>` : ''}` : this.cases.map((x) => `<button class="caseRow" data-act="case:${h(x.id)}"><div><strong>${h(x.title)}</strong><small>${h(x.id)} · ${span(x.start)}</small></div><span>${h(states[x.state])}</span>${icon('next')}</button>`).join('') || '<p>暂无工单。可从值守记录或对话中建立调查。</p>'}</div>`;
    } else {
      const p = this.provider;
      feed.innerHTML = `<div class="workspace settings"><h2>模型服务</h2>${!p ? '<p>读取配置中…</p>' : `<p>使用兼容 Chat Completions 的服务。连接测试只发送格式探针。</p><label>服务地址<input id="endpoint" value="${h(p.endpoint)}"></label><label>模型 ID<input id="model" value="${h(p.model)}"></label><label>API Key<input id="key" type="password" autocomplete="off" placeholder="${p.key_configured ? '已配置，留空沿用' : '填写服务商密钥'}"></label><label><input type="checkbox" id="allow" ${p.allow_data_send ? 'checked' : ''}>允许发送设备摘要、诊断证据、工单及问题</label><label><input type="checkbox" id="auto" ${p.auto ? 'checked' : ''}>每次收到正式回传后自动巡检</label><div class="actions">${btn('provider:disable', '停用')}${btn('provider:test', '测试连接')}${btn('provider:save', '保存并启用', '', 'primary')}</div>`}</div>`;
    }
    this.ready();
  }
  side() {
    const p = el('panel');
    const c = this.ctx;
    const v = this.sample;
    const tab = this.panel;
    p.innerHTML = `<div class="tabs">${(['context', 'tools', 'knowledge'] as const).map((k, i) => btn('side:' + k, ['上下文', '工具箱', '知识库'][i], k, k === tab ? 'active' : '')).join('')}${btn('toggle', '关闭面板', 'close', 'icon')}</div><div id="inside"></div>`;
    const inside = el('inside');
    if (tab === 'context') {
      inside.innerHTML = `<div class="line"><b>当前观测</b><small>${this.selected ? '历史回看' : '跟随设备'}</small></div><div class="date">${this.periodLabel}</div>${row('末次采样', time(v?.at, true))}${row(this.status?.live ? '快照接收' : '归档接收', time(this.status?.received, true))}${row('工控机心跳', `${time(this.host?.at)} · ${this.host?.fresh ? '在线' : '待核'}`)}<hr><div class="line"><b>设备回读</b><small>选择查看证据</small></div>${devices(
        v,
      )
        .map(
          (d) =>
            `<button class="device" data-act="cite:-1:${d.id}"><i class="dot ${d.opened === true ? '' : 'offline'}"></i><div><strong>${h(d.name)}</strong><small>${h(d.text)}</small></div><small>${h(d.port)}</small></button>`,
        )
        .join(
          '',
        )}<hr>${btn('map', '故障定位图谱', 'context', 'wide')}${btn('side:archive', '观测记录与参数', 'context', 'wide')}${btn('tool:light', '查看强度趋势', 'light', 'wide')}`;
    } else if (tab === 'tools')
      inside.innerHTML = `<b>查询工具</b><p>结果会添加到当前对话，点击引用可核对原始记录。</p>${(Object.keys(tools) as Tool[]).map((k) => btn('tool:' + k, tools[k].name, k, 'wide tool')).join('')}<hr>${btn('side:archive', '查看证据记录', 'context', 'wide')}`;
    else if (tab === 'knowledge') {
      inside.innerHTML = `${btn('map', '打开故障定位图谱', 'context', 'wide map-link')}<div class="line"><b>故障与设备知识</b><small>${this.library.length} 条假设</small></div><input id="search" placeholder="搜索弱光、联锁、变频器…" value="${h(this.search)}"><div id="found"></div>`;
      el<HTMLInputElement>('search').oninput = (e) => {
        this.search = (e.target as HTMLInputElement).value;
        this.filter();
      };
      this.filter();
    } else if (tab === 'archive') {
      inside.innerHTML = `<div class="line"><b>取证记录</b>${btn('export', '导出', 'export', 'small')}</div>${(c?.records ?? []).map((r) => btn('cite:-1:' + r.id, title(r.id), 'context', 'wide')).join('')}`;
    } else {
      const k = this.evidence;
      const fault = this.library.find((f) => 'fault:' + f.id === k);
      const content = this.src || c?.records.find((x) => x.id === k)?.text || '';
      inside.innerHTML = `${btn('side:' + (fault ? 'knowledge' : 'context'), '返回', 'back', 'small')}<h3>${h(this.refName(k))}</h3><small>${h(k)} · ${this.periodLabel}</small>${fault ? `<p>${h(fault.cause)}</p><b>核查方法</b><p>${h(fault.check)}</p>` : `<pre>${h(readable(content || '该时段没有这条证据'))}</pre>`}${fault || c?.records.some((r) => r.id === k) ? btn('pin:' + k, '加入对话上下文', 'pin', 'primary') : ''}`;
    }
    this.ready();
  }
  filter() {
    const key = this.search.trim().toLowerCase();
    const kb =
      this.ctx?.records.filter(
        (r) => /^(kb|design):/.test(r.id) && (title(r.id) + r.text).toLowerCase().includes(key),
      ) ?? [];
    const faults = this.library.filter((f) => Object.values(f).join('').toLowerCase().includes(key));
    el('found').innerHTML =
      `${kb.length ? `<details ${key ? 'open' : ''}><summary>设备原理与设计 · ${kb.length}</summary>${kb.map((r) => btn('cite:-1:' + r.id, title(r.id), 'knowledge', 'wide')).join('')}</details>` : ''}${faults.map((f) => `<button class="fault" data-act="cite:-1:fault:${h(f.id)}"><small>${h(f.id)} · ${h(f.group)}</small><b>${h(f.location)}</b><span>${h(f.cause)}</span></button>`).join('')}${!kb.length && !faults.length ? '<p>没有匹配的资料</p>' : ''}`;
  }
  show(tab: Panel) {
    this.panel = tab;
    document.body.classList.remove('collapsed');
    document.body.classList.add('expanded');
    this.side();
  }
  async ask(q: string, tool?: Tool) {
    const ctx = this.ctx,
      s = this.sample;
    const t = this.stamp;
    if (!ctx || !s || !t || !this.connected || this.busy || this.loading)
      return this.toast('请等待有效设备快照，或选择历史报告');
    if (!q.trim()) return;
    const live = this.status?.live === true;
    const bound = live ? 0 : t;
    const session: Session = this.current ?? {
      id: crypto.randomUUID(),
      start: bound,
      title: q.slice(0, 32),
      turns: [],
      pins: [...this.pins],
    };
    if (session.start !== bound) throw Error('会话时段不一致，请重新打开会话');
    this.current = session;
    this.selected = bound;
    this.page = 'chat';
    this.busy = true;
    this.threads = [session, ...this.threads.filter((x) => x.id !== session.id)].slice(0, 30);
    const prev = session.turns.filter((x) => x.from !== '请求失败').slice(-4);
    const pins = [...this.pins];
    const kind = tool ?? intent(q);
    const result = kind ? runTool(kind, ctx, s) : undefined;
    const turn: Turn = {
      liveAt: live ? t : undefined,
      q,
      answer: '',
      refs: tool ? (result?.refs ?? []) : [],
      from: tool ? '本地工具' : '正在核对',
      tool: kind,
      result: tool ? result : undefined,
    };
    session.turns.push(turn);
    if (el('question')) el<HTMLTextAreaElement>('question').value = '';
    this.draw();
    try {
      if (!tool) {
        const a = await api<Answer>('ask', {
          ...(live ? { live_at: t } : { start: t }),
          question: q,
          previous_questions: prev.map((m) => m.q),
          previous_answers: prev.map((m) =>
            live && m.liveAt !== t ? '' : (m.answer || m.result?.text || '').slice(0, 1400),
          ),
          evidence_ids: pins.length ? pins : undefined,
        });
        if (a.frame_id !== ctx.frame_id) throw Error('回答未对应本帧');
        turn.detailed = a.detailed;
        turn.showChecks = a.show_checks;
        if (a.fallback) {
          turn.from = '本地诊断';
          const followup = /^(那|它|为什么|还需|怎么|这个|具体|为何|为啥)/.test(q) && !kind && prev.length;
          const localQuestion = followup ? prev[prev.length - 1].q + ' ' + q : q;
          const reply = localReply(localQuestion, ctx, s, a, result);
          turn.answer = reply.text;
          turn.reason = a.reason !== '模型分析未启用' ? a.reason : undefined;
          turn.refs = [...new Set([...reply.refs, ...pins])];
          if (!a.investigations?.length) turn.faults = a.related?.slice(0, 3);
        } else {
          turn.from =
            a.mode === 'physics'
              ? '证据核对'
              : a.mode === 'reading'
                ? `设备读数 · ${time(a.sample_at)}`
                : a.model || 'S2';
          turn.assessment = a.assessment;
          if (a.assessment && a.related?.length) turn.faults = a.related;
          if (a.conflicts?.length)
            turn.reason = '已排除不受证据支持的表述：' + [...new Set(a.conflicts)].join('；');
          turn.answer = a.paragraphs?.map((p) => p.text).join('\n\n') ?? '';
          turn.refs = [...new Set(a.paragraphs?.flatMap((p) => p.cites) ?? [])];
          turn.sources = a.sources;
        }
        if (result?.series?.length && a.mode !== 'reading') turn.result = result;
        if (a.link?.state === 'overdue' && a.link.latest_start === t) turn.from += ' · 回传逾期，仅供回看';
        turn.groups = a.investigations;
      }
    } catch (e) {
      turn.from = '请求失败';
      turn.answer = err(e);
    } finally {
      if (live)
        turn.sources = {
          ...Object.fromEntries(
            ctx.records.filter((r) => turn.refs.includes(r.id)).map((r) => [r.id, r.text]),
          ),
          ...turn.sources,
        };
      this.busy = false;
      this.save();
      if (this.current === session && this.page === 'chat') this.draw();
      else {
        this.shell();
        this.ready();
      }
    }
  }
  caseDialog(op: 'open' | 'note' | 'close') {
    const dialog = el<HTMLDialogElement>('dialog');
    if (op === 'open' && this.status?.live) return this.toast('请先选择一份半小时报告，再关联调查工单');
    const start = this.stamp,
      id = this.caseId;
    const heading = { open: '建立调查', note: '记录核查结果', close: '关闭工单' }[op];
    dialog.innerHTML = `<form><h2>${heading}</h2><small>${op === 'open' ? span(start) : h(id)}</small><textarea id="note" required maxlength="900" rows="4" placeholder="${op === 'open' ? '填写调查问题' : '填写现场记录与结论'}">${h(op === 'open' ? (this.current?.title ?? this.groups[0]?.title ?? '') : '')}</textarea><div class="actions">${btn('cancel', '取消')}<button class="primary">${heading}</button></div></form>`;
    dialog.showModal();
    dialog.querySelector('form')!.onsubmit = async (e) => {
      e.preventDefault();
      const note = el<HTMLTextAreaElement>('note').value.trim();
      if (!note) return;
      const save = dialog.querySelector<HTMLButtonElement>('.primary')!;
      save.disabled = true;
      try {
        const c = await api<Ticket>('cases', { action: op, start, id, note });
        dialog.close();
        this.caseId = c.id;
        this.page = 'cases';
        await this.refresh(true);
        this.draw();
      } catch (e) {
        this.toast(err(e));
      } finally {
        save.disabled = false;
      }
    };
  }
  async action(action: string) {
    const [cmd, ...parts] = action.split(':'),
      arg = parts.join(':');
    document.body.classList.remove('rail-open');
    if (cmd === 'menu') {
      document.body.classList.add('rail-open');
      return;
    }
    if (cmd === 'toggle') {
      const hide = getComputedStyle(el('panel')).display !== 'none';
      document.body.classList.toggle('collapsed', hide);
      document.body.classList.toggle('expanded', !hide);
      return;
    }
    if (cmd === 'new') {
      this.current = undefined;
      this.page = 'chat';
      this.pins = [];
      if (el('question')) el<HTMLTextAreaElement>('question').value = '';
      this.draw();
      el('question')?.focus();
      return;
    }
    if (cmd === 'page') {
      this.page = arg as Page;
      this.caseId = '';
      this.current = undefined;
      this.pins = [];
      if (this.page === 'watch') {
        this.choose(0);
        return;
      }
      this.draw();
      if (arg === 'settings') {
        this.provider = await api<Provider>('model-provider');
        if (this.page === 'settings') this.content();
      }
      return;
    }
    if (cmd === 'session') {
      const x = this.threads.find((t) => t.id === arg);
      if (x) {
        if (el('question')) el<HTMLTextAreaElement>('question').value = '';
        this.choose(x.start, x);
      }
      return;
    }
    if (cmd === 'map') return this.openMap(arg);
    if (cmd === 'jump') return this.choose(Number(arg));
    if (cmd === 'refresh') return this.refresh(true);
    if (cmd === 'side') return this.show(arg as Panel);
    if (cmd === 'cite') {
      const i = Number(parts.shift());
      this.evidence = parts.join(':');
      this.src =
        (i >= 0 ? this.current?.turns[i]?.sources : this.status?.cloud?.sources)?.[this.evidence] ?? '';
      return this.show('evidence');
    }
    if (cmd === 'pin' || cmd === 'remove') {
      if (cmd === 'pin' && this.pins.length >= 10) return this.toast('一次最多选 10 条资料');
      this.pins = cmd === 'pin' ? [...new Set([...this.pins, arg])] : this.pins.filter((x) => x !== arg);
      if (this.page !== 'watch' && this.page !== 'chat') {
        this.page = 'chat';
        this.current = undefined;
        this.draw();
      }
      if (this.current) {
        this.current.pins = this.pins.slice();
        this.save();
      }
      this.compose();
      el('question')?.focus();
      return;
    }
    if (cmd === 'send') return this.ask(el<HTMLTextAreaElement>('question').value.trim());
    if (cmd === 'ask') return this.ask(arg);
    if (cmd === 'tool') return this.ask(tools[arg as Tool].name, arg as Tool);
    if (cmd === 'case') {
      this.page = 'cases';
      this.current = undefined;
      this.pins = [];
      this.caseId = arg;
      this.draw();
      return;
    }
    if (cmd === 'check-case') {
      const turn = this.current?.turns[Number(arg)];
      const check = turn?.assessment;
      if (!turn || !check || this.stamp !== this.current?.start || this.loading || !this.connected)
        return this.toast('请等待原时段加载完成');
      this.caseDialog('open');
      el<HTMLTextAreaElement>('note').value =
        `${turn.q.slice(0, 130)}\n观测：${check.finding}\n核查：${check.next}\n判别：${check.discriminate}`.slice(
          0,
          900,
        );
      return;
    }
    if (cmd === 'open-case') return this.caseDialog('open');
    if (cmd === 'note' || cmd === 'close') return this.caseDialog(cmd);
    if (cmd === 'cancel') return el<HTMLDialogElement>('dialog').close();
    if (cmd === 'discuss') {
      const c = this.cases.find((x) => x.id === arg);
      if (!c) return;
      this.selected = c.start;
      this.page = 'chat';
      this.stamp = 0;
      this.status = undefined;
      this.ctx = undefined;
      this.current = undefined;
      this.pins = [];
      this.draw();
      await this.refresh(true);
      if (this.stamp !== c.start || this.page !== 'chat') return;
      this.pins = this.ctxHas('case:' + c.id) ? ['case:' + c.id] : [];
      this.compose();
      el<HTMLTextAreaElement>('question').value = `请结合工单 ${c.id} 核查：${c.title}`.slice(0, 900);
      return;
    }
    if (cmd === 'review') {
      if (this.modelBusy || !this.stamp) return;
      this.modelBusy = true;
      const t = this.stamp;
      this.content();
      try {
        await api('analysis', { start: t });
        if (t === this.stamp) await this.refresh(true);
      } finally {
        this.modelBusy = false;
        this.content();
      }
      return;
    }
    if (cmd === 'export' || cmd === 'export-chat') {
      const a = document.createElement('a');
      a.href = URL.createObjectURL(
        new Blob([JSON.stringify(cmd === 'export' ? this.ctx : this.current, null, 2)], {
          type: 'application/json',
        }),
      );
      a.download = `libs-${this.stamp}-${cmd}.json`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
      return;
    }
    if (cmd === 'provider') {
      const field = (id: string) => el<HTMLInputElement>(id);
      const body = {
        action: arg,
        endpoint: field('endpoint').value,
        model: field('model').value,
        api_key: field('key').value,
        allow_data_send: field('allow').checked,
        auto: field('auto').checked,
      };
      await api('model-provider', body);
      if (arg === 'test') return this.toast('连接测试通过');
      this.provider = await api<Provider>('model-provider');
      if (this.page === 'settings') this.content();
      await this.refresh(true);
      this.toast('设置已保存');
      return;
    }
  }
  ctxHas(k: string) {
    return this.ctx?.records.some((r) => r.id === k);
  }
}
new Workspace();
