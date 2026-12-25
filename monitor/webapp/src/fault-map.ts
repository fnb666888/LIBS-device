import type { Fault, Context } from './evidence.js';
export type Route = {
  id: string;
  title: string;
  rules: string[];
  refs: string[];
  locations: string[];
  source: string;
  check: string;
};
export type Signal = {
  route: string;
  key: string;
  at?: number;
  kind: string;
  detail: string;
  confirmed: boolean;
  recovered: boolean;
};
export type ReadEvent = {
  at: number;
  errors: string[];
  parameters_ready?: boolean;
  stream_index?: number;
  intensity?: string;
  shots_failed?: number;
};
type Reference = {
  kind: string;
  name: string;
  locator: string;
  scope: string;
  origin: string;
  snapshot?: string;
};
type Registry = {
  revision: string;
  methods: string[];
  sources: Record<string, Reference>;
  observations: Record<string, string[]>;
  locations: Record<string, { refs: string[]; level: string; boundary: string }>;
};
export type MapData = { faults: Fault[]; routes: Route[]; version: string; provenance?: Registry };
const escape = (value: unknown) =>
  String(value ?? '').replace(
    /[&<>"']/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!,
  );
const clock = (v?: number) =>
  v
    ? new Date(v * 1000).toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit', hour12: false })
    : '';
const status = (s: Signal) =>
  s.kind === 'quality'
    ? '读数待核'
    : s.recovered
      ? '已恢复'
      : s.kind === 'unknown'
        ? '数据不足'
        : s.confirmed
          ? '已确认现象'
          : '待复核';
const pick = (key: string, text: string, cls = '') =>
  `<button type="button" data-map="${escape(key)}" class="${cls}">${escape(text)}</button>`;
function describe(content: string) {
  try {
    return JSON.stringify(JSON.parse(content), null, 2);
  } catch {
    return content;
  }
}
const fields: Record<string, string> = {
  events: '逐分钟接口错误',
  air_conditioner: '空调回读',
  cache: '业务缓存',
  ipc: '工控机状态',
  gate: '门禁状态',
  laser: '激光器',
  motor: '变频器',
  measurement: '测量作业',
  intensity: '强度摘要',
  stream: '显示帧队列',
  settings: '配置参数',
  history: '历史窗口',
  window: '回传窗口',
  indicator: '声光指示',
  spectrometer_channels: '光谱通道',
  prediction: '预测状态',
  rangefinder: '测距',
  ports: '端口枚举',
  health: '连接状态',
};
const refName = (id: string) =>
  fields[id] ?? (id.startsWith('trend:') ? `趋势 · ${id.split('.').at(-1)}` : id);
function proof(registry: Registry | undefined, route: Route, id: string, offline: boolean) {
  if (!registry) return '';
  const mode = registry.locations[id];
  if (!mode) return '<p>尚未登记核查来源</p>';
  const observed = registry.observations[route.id] ?? [];
  function source(key: string) {
    const s = registry!.sources[key];
    if (!s) return '';
    const link = s.snapshot
      ? `https://github.com/fnb666888/LIBS-device/blob/${s.snapshot}/${s.origin.split('/').map(encodeURIComponent).join('/')}`
      : s.origin;
    const url = link.startsWith('https://') ? link : '';
    const label = observed.includes(key)
      ? mode.refs.includes(key)
        ? '现象与部位'
        : '现象判据'
      : registry!.methods.includes(key)
        ? '建图方法'
        : '核查部位';
    return `<div class="source-row"><small>${label} · ${escape(s.kind)}　${escape(key)}</small><b>${escape(s.name)}</b><div>${escape(s.locator)}</div><p>${escape(s.scope)}</p>${s.snapshot ? `<code>${escape(s.origin)} @ ${escape(s.snapshot.slice(0, 8))}</code>` : ''}${offline && url ? `<a href="${escape(url)}" target="_blank" rel="noopener noreferrer">查看原始资料 ↗</a>` : `<code class="source-url">${escape(url)}</code>`}</div>`;
  }
  const refs = [...new Set([...observed, ...mode.refs])];
  return `<div class="fm-box fm-proof"><div class="proof-heading"><b>这条关系的依据</b><span>${escape(mode.level)}</span></div><p>${escape(mode.boundary)}</p><details><summary>查看 ${refs.length} 条来源、章节和适用范围</summary>${refs.map(source).join('')}</details><details><summary>建图方法与验证流程</summary><p>失效模式分析：按部件与功能整理失效及影响。故障树分析：从现象倒查可能部位。本站连线仅表示排查路径，尚未建立完整的与门、或门或失效概率。</p><p>根因分析：先核对现场证据与反证，再记录独立测试、维修措施、复测结果和工程师结论。工单关闭本身不能证明原因。</p>${registry.methods.map(source).join('')}</details></div>`;
}
export function renderMap(
  root: HTMLElement,
  data: MapData,
  context?: Context,
  period = '',
  focus = '',
  onPin?: (id: string) => void,
) {
  const { routes, faults } = data;
  const signals = context?.signals ?? [];
  const grouped = [...new Set(faults.map((f) => f.group))];
  const byId = new Map(faults.map((f) => [f.id, f]));
  const signalFor = (r: Route) => signals.filter((s) => s.route === r.id);
  const ordered = [...routes].sort((a, b) => Number(!!signalFor(b).length) - Number(!!signalFor(a).length));
  const linked = (f: string) => ordered.filter((r) => r.locations.includes(f));
  let current = ordered.find((r) => r.id === focus) ?? linked(focus)[0] ?? ordered[0];
  let selected = byId.has(focus) ? focus : '';
  let category = '',
    query = '';
  root.innerHTML = `<div class="fm"><div class="fm-head"><div><small>LIBS-DX　/　${escape(context ? period : '离线知识版 · 不含现场读数')}</small><h2>故障定位图谱</h2></div><div class="fm-stats">${grouped.length} 个子系统　·　${routes.length} 类现象　·　${faults.length} 个核查项</div>${onPin ? pick('exit', '关闭', 'fm-exit') : ''}</div>
 <div class="fm-nav"><input type="search" aria-label="搜索故障和位置" placeholder="搜现象、位置、编号或错误码…"><div class="fm-filters"></div></div>
 <div class="fm-work"><section class="fm-menu"></section><section class="fm-canvas"></section></div></div>`;
  const get = (s: string) => root.querySelector<HTMLElement>(s)!;
  const search = root.querySelector<HTMLInputElement>('input')!;
  function list() {
    const isHit = (f: Fault) =>
      !query ||
      [f.id, f.group, f.keywords, f.cause, f.location, f.check].join(' ').toLowerCase().includes(query);
    const matches = ordered.filter((r) => {
      const tag = [r.id, r.title, r.source, r.check, ...r.refs, ...r.rules]
        .join(' ')
        .toLowerCase()
        .includes(query);
      return (
        (category !== '*' || signalFor(r).length > 0) &&
        r.locations.some((id) => {
          const f = byId.get(id)!;
          return (!category || category === '*' || f.group === category) && (tag || isHit(f));
        })
      );
    });
    get('.fm-filters').innerHTML =
      pick('group:', '全部', category === '' ? 'picked' : '') +
      (context
        ? pick(
            'group:*',
            `本帧线索 ${new Set(signals.map((s) => s.route)).size}`,
            category === '*' ? 'picked' : '',
          )
        : '') +
      grouped
        .map((g) =>
          pick(
            'group:' + g,
            `${g} ${faults.filter((f) => f.group === g).length}`,
            g === category ? 'picked' : '',
          ),
        )
        .join('');
    if (!matches.length) {
      get('.fm-menu').innerHTML = '';
      get('.fm-canvas').innerHTML = '<p class="fm-empty">当前筛选没有对应现象。可选择“全部”查看故障库。</p>';
      return;
    }
    if (!matches.includes(current)) {
      current = matches[0];
      selected = '';
    }
    get('.fm-menu').innerHTML =
      `<div class="fm-kicker">现象索引　${matches.length}</div>` +
      matches
        .map((r) => {
          const hit = signalFor(r)[0];
          return `<button type="button" class="${r.id === current.id ? 'picked' : ''}" data-map="route:${r.id}"><span>${escape(r.title)}</span><small class="${hit ? 'fm-flag' : ''}">${hit ? status(hit) : r.rules.length ? `${r.locations.length} 项` : '需核查'}</small></button>`;
        })
        .join('');
    const order = context?.investigations.find((i) => signalFor(current).some((s) => s.key === i.issue));
    const ids = [
      ...new Set([
        ...(order?.top3 ?? []).map((f) => f.id).filter((id) => current.locations.includes(id)),
        ...current.locations,
      ]),
    ];
    if (!ids.includes(selected)) {
      selected =
        ids.find((id) => {
          const f = byId.get(id)!;
          return (!category || category === '*' || f.group === category) && isHit(f);
        }) ?? ids[0];
    }
    const f = byId.get(selected)!;
    const hits = signalFor(current);
    const others = linked(f.id).filter((r) => r !== current);
    const events = (context?.events ?? []).filter(
      (e) =>
        current.id === 'pipe' ||
        (current.id === 'quality' && e.intensity === 'unavailable') ||
        (current.id === 'missinggate' && e.parameters_ready == null) ||
        (current.id === 'missingstream' && e.stream_index == null),
    );
    const symptom = hits.length
      ? hits
          .map((s) => `<span class="fm-flag">${status(s)}${s.at ? ` · 最后记录 ${clock(s.at)}` : ''}</span>`)
          .join('')
      : context
        ? '本帧未关联此现象'
        : '待核查现象';
    const refs = current.refs
      .map((k) => {
        const v = context?.records.find((r) => r.id === k);
        return v
          ? `<details><summary>${escape(refName(k))}</summary><pre>${escape(describe(v.text))}</pre></details>`
          : `<span>${escape(refName(k))}</span>`;
      })
      .join('');
    const info = hits.map((s) => `<div><b>${escape(s.key)}</b>　${escape(s.detail)}</div>`).join('');
    get('.fm-canvas').innerHTML =
      `<div class="fm-sub"><strong>${escape(current.title)}</strong><span>${symptom}</span></div>
 <div class="fm-legend">连线代表排查关系，不能单凭关联认定部件损坏。${order ? '前三项采用所选时段的' + (order.source === 'model' ? '模型' : '规则') + '排序。' : ''}</div>
 <div class="fm-tree"><div class="fm-root"><small>01　观察现象</small><b>${escape(current.title)}</b><span>${current.rules.length ? '关联规则' : '需结合现场核查'}</span>${current.rules.map((k) => `<code>${escape(k)}</code>`).join('')}</div>
 <div class="fm-nodes">${ids
   .map((id) => {
     const x = byId.get(id)!;
     return `<div class="fm-node"><button type="button" data-map="loc:${id}" class="${id === selected ? 'picked' : ''}"><small>${id}　${escape(x.group)}</small><b>${escape(x.location)}</b></button></div>`;
   })
   .join('')}</div>
 <div class="fm-detail"><small>02　候选原因　/　${escape(f.id)}</small><b>${escape(f.cause)}</b><hr><small>03　如何核实</small><p>${escape(f.check)}</p>${onPin ? pick('pin:' + f.id, '加入对话上下文', 'fm-pin') : ''}</div></div>
 ${info ? `<div class="fm-box fm-observed"><b>本帧记录</b>${events.length ? events.map((e) => `<div><b>${clock(e.at)}</b>　${escape(e.errors.join('；'))}</div>`).join('') : info}</div>` : ''}
 <div class="fm-box"><b>判断依据</b><p>${escape(current.check)}</p><small>来源：${escape(current.source)}</small><div class="fm-refs">${refs}</div></div>
 ${proof(data.provenance, current, selected, !onPin)}
 ${others.length ? `<div class="fm-also">同一位置还关联 ${others.map((r) => pick('related:' + r.id, r.title)).join('')}</div>` : ''}`;
    get('.fm-canvas').scrollTop = 0;
  }
  root.onclick = (e) => {
    const act = (e.target as HTMLElement).closest<HTMLElement>('[data-map]')?.dataset.map;
    if (!act) return;
    const [cmd, arg] = act.split(':');
    if (cmd === 'exit') {
      (root as HTMLDialogElement).close();
      return;
    }
    if (cmd === 'pin') {
      onPin?.(arg);
      return;
    }
    if (cmd === 'group') {
      category = arg;
      selected = '';
      query = search.value = '';
    }
    if (cmd === 'loc') selected = arg;
    if (cmd === 'related' || cmd === 'route') {
      current = routes.find((r) => r.id === arg)!;
      if (cmd === 'related') {
        category = query = search.value = '';
      } else selected = '';
    }
    list();
  };
  search.oninput = () => {
    query = search.value.trim().toLowerCase();
    selected = '';
    if (query) {
      category = '';
      const exact = byId.get(query.toUpperCase());
      if (exact) {
        selected = exact.id;
        current = linked(selected)[0];
      }
    }
    list();
  };
  list();
}
