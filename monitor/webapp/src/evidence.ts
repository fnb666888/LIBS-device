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
    inspection?: {
      active?: boolean;
      phase?: string;
      position_state?: string;
      feed_mask?: number;
      round?: number;
      visit?: number;
      setup_missing?: string;
    };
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
export type Assessment = {
  id: string;
  route: string;
  finding: string;
  boundary: string;
  next: string;
  discriminate: string;
  cites: string[];
};
export type Answer = {
  assessment?: Assessment;
  conflicts?: string[];
  sample_at?: number;
  link?: { state: string; latest_start?: number };
  mode?: string;
  style?: string;
  show_checks?: boolean;
  detailed?: boolean;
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
  live?: boolean;
  fresh?: boolean;
  sample_at?: number;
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
  limits: '测量与判断边界',
  'constraint:measurement': '物理证据核对',
  'observation:pipe': '接口与强度时间线',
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
  inspection: '双带巡检',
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
export function inspectionText(s?: Sample) {
  const v = s?.status?.inspection;
  if (!v || s?.status?.running !== true) return '巡检状态未知';
  const phases: Record<string, string> = {
    idle: '自动巡检已停用',
    setup: '等待标定和配置',
    starting: '巡检启动中',
    waiting_position: '等待位置确认',
    waiting_signal: '等待来料信号',
    waiting_feed: '原位待料',
    waiting_material: '料层或距离超窗',
    waiting_range: '等待新测距',
    preparing: '准备检测',
    measuring: '检测作业中',
    moving: '正在换带',
    round_end: '本轮结束',
    fault: '巡检异常停止',
  };
  const positions: Record<string, string> = {
    at_A: '在 A 带',
    at_B: '在 B 带',
    moving_A_to_B: 'A → B',
    moving_B_to_A: 'B → A',
  };
  const feed = ['两带无料', 'A 带来料', 'B 带来料', '两带来料'][v.feed_mask ?? -1] ?? '来料未知';
  return [
    phases[v.phase ?? ''] ?? '巡检状态未知',
    positions[v.position_state ?? ''] ?? '位置未确认',
    feed,
  ].join(' · ');
}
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
        inspectionText(s),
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

// Keep tool listings in the toolbox. Chat gives the requested reading or a short next check.
export function localReply(q: string, ctx: Context, s: Sample, a: Answer, output?: Output): Output {
  const d = s.diagnostics,
    air = d?.air_conditioner,
    laser = d?.laser,
    drive = d?.motor;
  const reply = (text: string, ...refs: string[]) => ({
    text,
    refs: refs.filter((k) => ctx.records.some((r) => r.id === k)),
  });
  if (/历史|上个时段|前六|上一帧/.test(q) && output) return output;
  const diagnostic =
    /为何|为什么|为啥|怎么|排查|原因|故障|异常|出错|不对|不准|坏了|有问题|应该|核实|检查/.test(q);
  const overview = /整机|所有设备|全部设备|全机/.test(q);
  if (!overview && /湿度|温湿度/.test(q)) {
    const raw = air?.humidity_percent;
    const temp = /温湿度|温度|柜温/.test(q) ? `柜温 ${value(air?.temperature_c, ' ℃')}。` : '';
    if (raw == null || air?.parameters_error) return reply(temp + '没有可用的湿度读数。', 'air_conditioner');
    if (raw === 0) {
      const fact = ctx.signals?.some((x) => x.route === 'humidity')
        ? '这个时段的湿度读数都是 0。'
        : '末次湿度读数为 0。';
      const alarm = Array.isArray(air?.alarms) && air.alarms.includes('humidity_sensor_fault');
      return reply(
        temp +
          fact +
          (alarm
            ? '空调报告了湿度探头故障，请核对探头和接线。'
            : diagnostic
              ? '还不能确定探头损坏。先看空调面板：面板也为零就核对探头和配置，面板有读数就查通信映射。'
              : '实际湿度待核实。'),
        'air_conditioner',
        'quality:humidity',
        'kb:route:humidity',
      );
    }
    return reply(temp + `湿度读数为 ${value(raw, '% RH')}。`, 'air_conditioner');
  }
  if (!overview && /激光.*温度|温度.*激光/.test(q))
    return reply(`没有激光器内部温度读数。过温告警：${value(laser?.overtemperature)}。`, 'laser');
  if (!overview && /柜温|柜内温度|空调温度|机柜温度|^温度/.test(q)) {
    if (output && /最高|最低|趋势|波动|变化/.test(q))
      return reply(
        output.text.split('\n').find((x) => x.startsWith('柜温')) ?? '此时段没有柜温样本。',
        'trend:air_conditioner.temperature_c',
      );
    return reply(
      air?.temperature_c == null || air?.parameters_error
        ? '没有可用的柜温读数。'
        : `柜内温度 ${value(air.temperature_c, ' ℃')}。`,
      'air_conditioner',
    );
  }
  if (!overview && /弱光|光谱弱|强度|信号弱/.test(q)) {
    const x = d?.intensity;
    const hasAlarm = x?.alarm || x?.opened || x?.state === 'weak';
    const sentence = hasAlarm
      ? '记录到弱光告警。'
      : output?.series?.length
        ? `本时段最低相对强度为 ${value(Math.min(...output.series.map((p) => p[1])), '%')}。`
        : x?.state === 'idle'
          ? '末次采样没有新光谱，无法判断是否弱光。'
          : x?.state === 'measured'
            ? `末次相对强度为 ${value(x.min_ratio_pct, '%')}。`
            : '没有足够的可比光谱，暂时无法判断强度。';
    return reply(
      sentence + (diagnostic ? '先核对样品和采集参数是否一致，再检查收光窗口。' : ''),
      'intensity',
      'trend:intensity.min_ratio_pct',
      'measurement',
    );
  }
  if (!overview && /触发|布防/.test(q))
    return reply(
      `已采集 ${value(s.measurement?.shots_captured, ' 次')}，失败 ${value(s.measurement?.shots_failed, ' 次')}。仅凭这些记录无法确认外触发波形。`,
      'measurement',
      'gate',
      'kb:sequence',
    );
  if (!overview && /变频|大电机|电机|移位/.test(q)) {
    const stopped = drive?.stopped === true && drive?.frequency_hz === 0;
    const normal = stopped && drive?.fault_code === 0 && drive?.jog_requested === false;
    return reply(
      `变频器给定 ${value(drive?.reference_hz, ' Hz')}，输出 ${value(drive?.frequency_hz, ' Hz')}。` +
        (normal ? '检测头已停稳，未收到点动请求。' : `故障码：${value(drive?.fault_code)}。`),
      'motor',
    );
  }
  const device = devices(s).find((x) =>
    x.name === '柜内环境'
      ? q.includes('空调')
      : q.includes(x.name.slice(0, 2)) ||
        (x.port.startsWith('COM') &&
          q
            .toUpperCase()
            .match(/COM\d+/g)
            ?.includes(x.port.toUpperCase())),
  );
  if (!overview && device)
    return reply(`${device.name}（${device.port}）：${device.text}。`, 'health', device.id);
  if (/强度|采集|故障|整机|异常|状态|有什么问题|正常吗/.test(q)) {
    const active =
      ctx.signals?.filter((x) => x.kind !== 'quality' && x.kind !== 'unknown' && !x.recovered) ?? [];
    if (active.length)
      return reply(
        active
          .map((x) => ctx.investigations.find((g) => g.issue === x.key)?.title ?? x.detail)
          .slice(0, 3)
          .join('；') + '。',
        'window',
        ...active.map((x) => 'issue:' + x.key),
      );
    if (
      ctx.signals?.some((x) => x.key === 'intensity.INCOMPLETE' && !x.recovered) &&
      d?.intensity?.state === 'idle'
    )
      return reply('没有新光谱，之前缺失的强度数据仍待复核。', 'window', 'intensity');
    return reply((a.summary?.split('。')[0] ?? '没有可供判断的状态记录') + '。', 'window');
  }
  if (output) return output;
  if (a.related?.length && diagnostic)
    return reply('可先核对' + a.related[0].location + '。' + a.related[0].check, 'fault:' + a.related[0].id);
  return reply('本地记录无法直接回答这个问题。请指定要查的设备或参数。');
}
