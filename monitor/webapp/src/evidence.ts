import type { Signal, ReadEvent } from './fault-map.js';
export type Row = { id: string; text: string };
export type Fault = {
  id: string;
  group: string;
  location: string;
  cause: string;
  check: string;
  keywords: string;
};
export type Issue = {
  issue: string;
  title: string;
  basis: string;
  at: number;
  source: string;
  confirmed: boolean;
  recovered: boolean;
  top3: Fault[];
};
export type Light = {
  alarm?: boolean;
  opened?: boolean;
  min_ratio_pct?: number;
  frames?: number;
  state?: string;
};
type Fields = Record<string, unknown>;
export type Sample = {
  at: number;
  status?: {
    health?: Record<string, { opened?: boolean; endpoint?: string }>;
    indicator?: Fields;
    gate?: { allowed?: boolean; blocked_by?: string[] };
    running?: boolean;
    prediction?: Fields;
  };
  diagnostics?: {
    laser?: Fields;
    motor?: Fields;
    rangefinder?: Fields;
    air_conditioner?: Fields;
    spectrometer_channels?: Fields[];
    ipc?: Fields;
    intensity?: Light;
  };
  measurement?: Fields;
  stream?: Fields;
  errors?: string[];
};
export type Context = {
  signals?: Signal[];
  events?: ReadEvent[];
  frame_id: string;
  version: string;
  records: Row[];
  investigations: Issue[];
  related?: Fault[];
};
export type Answer = {
  frame_id: string;
  model?: string;
  fallback?: boolean;
  reason?: string;
  summary?: string;
  paragraphs?: { text: string; cites: string[] }[];
  sources?: Record<string, string>;
  investigations?: Issue[];
  related?: Fault[];
};
export type Status = {
  station: string;
  preview?: boolean;
  cloud_enabled: boolean;
  auto_review: boolean;
  received?: number;
  cloud?: Answer;
  link: { state: string; missed: number };
  report?: {
    start: number;
    id: string;
    summary: string;
    state: string;
    samples: number;
    latest: Sample;
    issues: Record<
      string,
      { title: string; detail: string; last: number; recovered: boolean; confirmed: boolean }
    >;
  };
};
export type Host = {
  fresh: boolean;
  at: number;
  alert?: Issue;
  ipc?: { intensity?: Light; businessd_reachable?: boolean; cpu_pct?: number; memory_pct?: number };
};
export type Ticket = {
  id: string;
  title: string;
  source: string;
  start: number;
  state: string;
  updates: { at: number; note: string; action: string }[];
};
export type Tool = 'read' | 'trend' | 'trigger' | 'history' | 'light';
export const tools: Record<Tool, { name: string; refs: string[] }> = {
  read: {
    name: '读取整机状态',
    refs: [
      'health',
      'laser',
      'motor',
      'air_conditioner',
      'rangefinder',
      'spectrometer_channels',
      'indicator',
      'ipc',
    ],
  },
  trend: {
    name: '统计参数趋势',
    refs: [
      'trend:rangefinder.distance_mm',
      'trend:air_conditioner.temperature_c',
      'trend:motor.frequency_hz',
      'trend:laser.discharge_counter',
      'trend:ipc.cpu_pct',
    ],
  },
  trigger: {
    name: '核对采集链路',
    refs: ['gate', 'laser', 'measurement', 'settings', 'stream', 'kb:sequence', 'kb:gate'],
  },
  history: { name: '对比前六个时段', refs: ['history', 'window'] },
  light: {
    name: '分析相对强度',
    refs: ['intensity', 'trend:intensity.min_ratio_pct', 'kb:intensity', 'measurement'],
  },
};
export const labels: Record<string, string> = {
  window: '回传窗口',
  ports: '端口枚举',
  cache: '缓存状态',
  events: '逐分钟接口错误',
  'quality:humidity': '湿度读数核查',
  health: '设备连接',
  rangefinder: '测距仪',
  laser: '激光器',
  motor: '检测头移位',
  indicator: '声光灯',
  spectrometer_channels: '光谱仪',
  air_conditioner: '柜内空调',
  gate: '测量门禁',
  settings: '采集参数',
  prediction: '算法状态',
  measurement: '测量作业',
  stream: '显示队列',
  ipc: '工控机',
  intensity: '光谱强度',
  history: '历史时段',
  previous: '上帧末次回读',
  overview: '测量原理',
  aux: '测距、温控与指示',
  topology: '设备连接关系',
  sequence: '采集顺序',
  pipeline: '数据处理链路',
  spectrometer: '光谱仪',
  time: '时间与回传',
  vfd_codes: '变频器故障码',
  'design:status': '设计资料状态',
  version: '知识版本',
  distance_mm: '距离',
  temperature_c: '柜温',
  min_ratio_pct: '最低相对强度',
  frequency_hz: '输出频率',
  discharge_counter: '累计放电',
  cpu_pct: '处理器占用',
  work_state: '工作态',
  humidity_percent: '湿度',
  memory_pct: '内存占用',
  confidence_percent: '测距置信度',
  sample_counter: '测距计数',
  disk_free_bytes: '磁盘可用空间',
  shots_captured: '采集计数',
  shots_failed: '采集失败',
  disk_writes_failed: '写盘失败',
  dropped_frames: '显示丢帧',
  completed: '计算完成',
};
export function title(id: string) {
  const key = id.split(/[.:]/).at(-1)!;
  return (
    labels[id] ??
    (id.startsWith('kb:') ? '原理 · ' : id.startsWith('trend:') ? '趋势 · ' : '') + (labels[key] ?? id)
  );
}
export const time = (n?: number, day = false) =>
  n
    ? new Date(n * 1000).toLocaleString('zh-CN', {
        hour12: false,
        hour: '2-digit',
        minute: '2-digit',
        ...(day ? { month: '2-digit', day: '2-digit' } : {}),
      })
    : '—';
export const span = (n?: number) => (n ? `${time(n, true)} – ${time(n + 1800)}` : '等待正式回传');
export const value = (x: unknown, u = '') =>
  typeof x === 'number'
    ? `${+x.toFixed(2)}${u}`
    : typeof x === 'boolean'
      ? x
        ? '是'
        : '否'
      : typeof x === 'string' && x
        ? x
        : '未知';
export const lightText = (x?: Light) =>
  x?.alarm || x?.opened
    ? '弱光告警'
    : x?.state === 'measured'
      ? value(x.min_ratio_pct, '%')
      : ((
          {
            idle: '未采集',
            learning: '学习基线',
            unavailable: '数据不足',
            reset: '重建基线',
            weak: '强度偏弱',
          } as Record<string, string>
        )[x?.state ?? ''] ?? '无强度记录');
export function devices(s?: Sample) {
  const d = s?.diagnostics,
    st = s?.status,
    sp = d?.spectrometer_channels?.[0],
    air = d?.air_conditioner,
    laser = d?.laser;
  const data: [string, string, string][] = [
    [
      'laser',
      '激光器',
      `${['待机', '工作放电', '自适应', '工作未放电'][Number(laser?.work_state)] ?? '未知'} · 故障位 ${value(laser?.fault_bits)}`,
    ],
    ['spectrometer', '光谱仪', `${value(sp?.serial)} · ${value(sp?.pixels, ' px')}`],
    [
      'motor',
      '检测头移位',
      `输出 ${value(d?.motor?.frequency_hz, ' Hz')} · 停稳 ${value(d?.motor?.stopped)}`,
    ],
    [
      'rangefinder',
      '测距仪',
      `${value(d?.rangefinder?.distance_mm, ' mm')} · 置信度 ${value(d?.rangefinder?.confidence_percent, '%')}`,
    ],
    [
      'air_conditioner',
      '柜内环境',
      `${value(air?.temperature_c, ' ℃')} · 湿度 ${air?.humidity_percent === 0 ? '0 待核' : value(air?.humidity_percent, '%')}`,
    ],
    ['indicator', '声光灯', `执行核验 ${value(st?.indicator?.applied)}`],
  ];
  return data.map(([key, name, text]) => {
    const h = st?.health?.[key];
    return {
      id: key === 'spectrometer' ? 'spectrometer_channels' : key,
      name,
      text,
      port: key === 'spectrometer' ? 'USB' : h?.endpoint || '未上报',
      opened: h?.opened,
    };
  });
}
export type Output = { text: string; refs: string[]; series?: [number, number][] };
export function runTool(kind: Tool, ctx: Context, s: Sample): Output {
  const refs = tools[kind].refs.filter((k) => ctx.records.some((r) => r.id === k));
  const read = (id: string) => {
    const str = ctx.records.find((x) => x.id === id)?.text;
    try {
      return JSON.parse(str ?? 'null');
    } catch {
      return null;
    }
  };
  const d = s.diagnostics,
    m = s.measurement,
    g = s.status?.gate,
    l = d?.laser;
  if (kind === 'read')
    return {
      refs,
      text: [
        `快照 ${time(s.at, true)} · 业务进程运行：${value(s.status?.running)}`,
        ...devices(s).map(
          (x) =>
            `${x.name}（${x.port}） · ${x.opened === true ? '已打开' : x.opened === false ? '未打开' : '未核实'} · ${x.text}`,
        ),
        `工控机 · CPU ${value(d?.ipc?.cpu_pct, '%')} · 内存 ${value(d?.ipc?.memory_pct, '%')}`,
      ].join('\n'),
    };
  if (kind === 'trigger')
    return {
      refs,
      text: [
        `测量门禁：${g?.allowed === true ? '已放行' : g?.allowed === false ? '未放行' : '未知'} ${(g?.blocked_by ?? []).join('、')}`,
        `激光联锁闭合：第一路 ${value(l?.interlock_1)}，第二路 ${value(l?.interlock_2)}。累计放电 ${value(l?.discharge_counter)} 次。`,
        `正在采集：${value(m?.running)} · 已采 ${value(m?.shots_captured)} · 失败 ${value(m?.shots_failed)} · 停机确认 ${value(m?.stop_confirmation)}`,
        `末次错误：${m?.last_error_code || m?.last_error_message || '未上报错误码'}。`,
        `光谱仪先布防，再等外触发。仅凭这些缓存无法证明物理触发边沿正确。`,
      ].join('\n'),
    };
  if (kind === 'history') {
    const list = read('history') as
      | {
          start: number;
          missing?: boolean;
          state: string;
          issues: string[];
          samples: number;
          intensity_min_pct?: number;
        }[]
      | null;
    return {
      refs,
      text:
        list
          ?.map(
            (w) =>
              `${span(w.start)}   ${w.missing ? '缺帧' : `${w.samples} 条 · ${w.issues.length} 项异常 · 最低强度 ${value(w.intensity_min_pct, '%')}`}`,
          )
          .join('\n') || '没有可比较的历史窗口。',
    };
  }
  const lines: string[] = [];
  let series: [number, number][] | undefined;
  for (const id of refs.filter((r) => r.startsWith('trend:'))) {
    const text = ctx.records.find((r) => r.id === id)!.text;
    const at = text.indexOf('[[');
    if (at < 0) continue;
    const a = JSON.parse(text.slice(at)) as [number, number][];
    if (!a.length) continue;
    const vs = a.map((p) => p[1]);
    const u =
      (
        {
          distance_mm: ' mm',
          temperature_c: ' ℃',
          min_ratio_pct: '%',
          frequency_hz: ' Hz',
          cpu_pct: '%',
          discharge_counter: ' 次',
        } as Record<string, string>
      )[id.split('.').at(-1)!] ?? '';
    lines.push(
      `${title(id).replace('趋势 · ', '')}：${value(Math.min(...vs), u)} – ${value(Math.max(...vs), u)}，末次 ${value(vs.at(-1), u)}（${vs.length} 个有效样本）`,
    );
    if (kind === 'light') series = a;
  }
  if (kind === 'light') {
    lines.unshift(`末次：${lightText(d?.intensity)}。${!series ? '本时段没有可比较的强度样本。' : ''}`);
    lines.push('同通道最近 12 个合格正值的中位数作参考。连续 3 帧低于 60% 告警，连续 3 帧达到 75% 恢复。');
  }
  return { refs, text: lines.join('\n') || '本时段没有可统计的样本。', series };
}
export function intent(q: string): Tool | undefined {
  if (/触发|光闸|门禁|联锁|布防|停机/.test(q)) return 'trigger';
  if (/弱光|强度|信号弱/.test(q)) return 'light';
  if (/历史|前六|上个时段|上一帧/.test(q)) return 'history';
  if (/趋势|变化|最高|最低|波动|范围/.test(q)) return 'trend';
  if (/整机|状态|温度|湿度|光谱|距离|测距|激光|电机|变频|端口|串口|空调|工控|蜂鸣|三色灯|COM\d+/i.test(q))
    return 'read';
}
