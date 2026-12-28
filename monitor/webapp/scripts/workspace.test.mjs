import { Window } from 'happy-dom';
import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { renderMap } from '../dist/fault-map.js';
import { localReply } from '../dist/evidence.js';
const win = new Window({ url: 'http://127.0.0.1:8792/' });
const { document, localStorage } = win;
Object.assign(globalThis, { window: win, location: win.location, document, localStorage });
document.body.innerHTML = '<div id="app"></div>';
const jobs = [],
  requests = [];
const t = 1800000000;
let liveSample,
  expired = false;
let latest = t,
  refresh;
const original = globalThis.setInterval;
globalThis.setInterval = (fn, ms, ...args) => {
  if (ms === 15000) {
    refresh = fn;
    return 0;
  }
  return original(fn, ms, ...args);
};
const issue = {
  issue: 'intensity.WEAK',
  title: '光谱相对强度偏弱',
  confirmed: true,
  recovered: false,
  at: t,
  source: 'rules',
  basis: '低强度',
  top3: ['入射', '耦合', '样面'].map((location, i) => ({
    id: 'O0' + (i + 1),
    location,
    group: '光路',
    keywords: '弱光',
    cause: '原因',
    check: '对照记录',
  })),
};
globalThis.fetch = async (path, opts) => {
  const url = new URL(path, win.location.href);
  assert.equal(opts.headers['X-Libs-Monitor'], 'local');
  const start = Number(url.searchParams.get('start')) || latest,
    frame_id = url.searchParams.has('live_at') ? 'demo:live:' + liveSample : 'demo:' + start,
    body = opts.body ? JSON.parse(opts.body) : null;
  const records = [
    { id: 'laser', text: '{"work_state":0}' },
    { id: 'gate', text: '许可' },
    {
      id: 'trend:intensity.min_ratio_pct',
      text:
        '有效 2/30 [UTC秒,值] ' +
        JSON.stringify([
          [start, 70],
          [start + 60, 45],
        ]),
    },
  ];
  const latestSample = {
    at: start + 1500,
    diagnostics: { motor: { frequency_hz: 0 }, laser: { work_state: 0 } },
    status: { health: { motor: { endpoint: 'COM98', opened: true } }, gate: { allowed: true } },
  };
  let data;
  requests.push({ path: url.pathname.slice(4), body });
  switch (url.pathname.slice(4)) {
    case 'history':
      data = { windows: [latest, t, t - 1800] };
      break;
    case 'status':
      if (liveSample && url.searchParams.has('current')) {
        data = {
          station: 'demo',
          live: true,
          fresh: !expired,
          sample_at: liveSample,
          link: { state: 'received' },
          report: expired
            ? undefined
            : {
                start: latest,
                id: 'demo:live:' + liveSample,
                latest: {
                  ...latestSample,
                  at: liveSample,
                  status: {
                    ...latestSample.status,
                    running: true,
                    inspection: { phase: 'idle', position_state: 'at_B' },
                  },
                },
                samples: 1,
                state: 'normal',
                issues: {},
              },
        };
        break;
      }
      data = {
        station: 'demo',
        link: { state: 'received' },
        report: { start, id: frame_id, state: 'normal', samples: 30, latest: latestSample, issues: {} },
      };
      break;
    case 'ipc':
      data = { fresh: true, at: t };
      break;
    case 'knowledge':
      data = {
        faults: issue.top3,
        version: 'test',
        routes: [
          {
            id: 'weak',
            title: '强度偏弱',
            rules: ['intensity.WEAK'],
            refs: ['gate'],
            locations: ['O01', 'O02', 'O03'],
            source: '规则',
            check: '核对强度',
          },
          {
            id: 'coupling',
            title: '核对光纤',
            rules: [],
            refs: ['laser'],
            locations: ['O02'],
            source: '现场核查',
            check: '检查端面',
          },
        ],
      };
      break;
    case 'context':
      data = {
        frame_id,
        records,
        investigations: [],
        signals: [{ route: 'weak', key: 'intensity.WEAK', detail: '历史低强度', recovered: true, at: t }],
      };
      break;
    case 'ask':
      if (body.live_at) {
        data = {
          mode: 'reading',
          frame_id: 'demo:live:' + body.live_at,
          paragraphs: [{ text: '当前已到 B 带。', cites: ['inspection'] }],
        };
        break;
      }
      if (body.question === '已在焦点吗？') {
        data = {
          mode: 'physics',
          frame_id: 'demo:' + body.start,
          assessment: {
            id: 'range_focus',
            route: 'weak',
            finding: '距离有记录。',
            boundary: '不能证明对焦。',
            next: '核对焦平面标定。',
            discriminate: '对照样面基准。',
            cites: ['gate'],
          },
          paragraphs: [{ text: '距离有记录。不能证明对焦。', cites: ['gate'] }],
        };
        break;
      }
      if (body.question === '柜温多少？') {
        data = {
          mode: 'reading',
          frame_id: 'demo:' + body.start,
          paragraphs: [{ text: '柜内温度 24 ℃。', cites: ['air_conditioner'] }],
          sources: { air_conditioner: '{"temperature_c":24}' },
        };
        break;
      }
      data = {
        frame_id: 'demo:' + body.start,
        fallback: true,
        summary: '本地记录',
        related: issue.top3,
        investigations: [],
      };
      break;
    case 'cases':
      if (!body) data = { items: jobs };
      else {
        if (body.action === 'open')
          jobs.push({ id: 'demo-case', title: body.note, start: body.start, state: 'open', updates: [] });
        else {
          jobs[0].updates.push({ ...body, at: t });
          if (body.action === 'close') jobs[0].state = 'closed';
        }
        data = jobs[0];
      }
      break;
    case 'model-provider':
      data = { endpoint: 'http://localhost', model: 'test', key_configured: false };
      break;
    default:
      throw Error(url.pathname);
  }
  return new Response(JSON.stringify(data));
};
const find = (key) => document.querySelector(`[data-act="${key}"]`);
const click = (key) => {
  const b = find(key);
  assert.ok(b, 'missing ' + key);
  assert.equal(b.disabled, false, key);
  b.click();
};
const tick = () => new Promise((r) => setTimeout(r, 20));
const input = (id, text) => {
  const e = document.getElementById(id);
  e.value = text;
  e.dispatchEvent(new win.Event('input'));
};
await import('../dist/main.js');
await tick();
globalThis.setInterval = original;
test('对话固定观测、证据选择、可复用工具、现场记录与换帧隔离', async () => {
  try {
    assert.match(document.body.textContent, /COM98/);
    assert.doesNotMatch(document.body.textContent, /COM11/);

    click('map');
    const map = document.getElementById('map');
    assert.equal(map.open, true);
    assert.match(map.textContent, /历史低强度/);
    const hit = (key) => map.querySelector(`[data-map="${key}"]`).click();
    hit('loc:O02');
    hit('related:coupling');
    assert.match(map.textContent, /检查端面/);
    hit('group:*');
    assert.equal(map.querySelectorAll('.fm-menu button').length, 1);
    hit('loc:O02');
    hit('pin:O02');
    assert.equal(map.open, false);
    assert.ok(find('remove:fault:O02'));
    click('remove:fault:O02');
    click('side:knowledge');
    input('search', '耦合');
    click('cite:-1:fault:O02');
    click('pin:fault:O02');
    input('question', '弱光怎么办？');
    click('send');
    await tick();
    const asks = () => requests.filter((x) => x.path === 'ask').map((x) => x.body);
    assert.ok(asks().length, document.body.textContent.slice(-550));
    assert.deepEqual(asks()[0].previous_questions, []);
    assert.deepEqual(asks()[0].evidence_ids, ['fault:O02']);
    assert.equal(document.querySelectorAll('.candidate').length, 3);
    assert.ok(!document.querySelector('.candidate').closest('.more').open);
    assert.ok(!document.querySelector('.turn .evidence').open);
    assert.doesNotMatch(document.querySelector('.response').textContent, /COM98|fault:|workspace|\{"/);
    assert.match(document.body.textContent, /45%/);
    latest = t + 1800;
    await refresh();
    await tick();
    input('question', '还需要什么证据？');
    click('send');
    await tick();
    assert.deepEqual(asks()[1].previous_questions, ['弱光怎么办？']);
    assert.equal(asks()[1].start, t);
    click('side:tools');
    click('tool:trigger');
    await tick();
    assert.match(document.body.textContent, /物理触发/);
    assert.equal(asks().length, 2);
    click('open-case');
    input('note', '核查焦面');
    document.querySelector('form').requestSubmit();
    await tick();
    assert.equal(jobs[0].start, t);
    click('note');
    input('note', '已核查');
    document.querySelector('form').requestSubmit();
    await tick();
    assert.equal(jobs[0].updates[0].note, '已核查');
    click('close');
    input('note', '已处理');
    document.querySelector('form').requestSubmit();
    await tick();
    assert.equal(jobs[0].state, 'closed');
    click('page:watch');
    await tick();
    input('question', '再读整机');
    click('send');
    await tick();
    assert.equal(asks()[2].start, latest);
    assert.deepEqual(asks()[2].previous_questions, []);
    assert.equal(asks()[2].evidence_ids, undefined);
    const session = JSON.parse(localStorage.getItem('libs:chat:demo'))[1];
    click('session:' + session.id);
    await tick();
    assert.match(document.body.textContent, /物理触发/);
    click('new');
    input('question', '柜温多少？');
    click('send');
    await tick();
    assert.equal(document.querySelector('.response').textContent, '柜内温度 24 ℃。');
    assert.equal(document.querySelector('.turn .call'), null);
    assert.equal(document.querySelector('.turn .candidate'), null);
    assert.equal(document.querySelector('.turn .evidence').open, false);
    input('question', '已在焦点吗？');
    click('send');
    await tick();
    const check = document.querySelector('.reasoning');
    assert.ok(check && !check.open);
    assert.match(check.textContent, /核对焦平面标定/);
    const count = jobs.length;
    click('check-case:1');
    assert.match(document.getElementById('note').value, /对照样面基准/);
    click('cancel');
    assert.equal(jobs.length, count);
    click('page:settings');
    await tick();
    input('key', 'dummy');
    await refresh();
    await tick();
    assert.equal(document.getElementById('key').value, 'dummy');
    assert.equal(requests.filter((x) => x.path === 'model-provider').length, 1);
    liveSample = latest + 123;
    click('page:watch');
    await tick();
    assert.match(document.body.textContent, /在 B 带/);
    input('question', '现在位置？');
    click('send');
    await tick();
    assert.equal(asks().at(-1).live_at, liveSample);
    assert.equal(asks().at(-1).start, undefined);
    liveSample += 60;
    await refresh();
    await tick();
    input('question', '现在位置？');
    click('send');
    await tick();
    assert.equal(asks().at(-1).live_at, liveSample);
    expired = true;
    click('page:watch');
    await tick();
    assert.match(document.body.textContent, /当前快照已过期/);
    assert.doesNotMatch(document.getElementById('inside').textContent, /COM98/);
    assert.ok(find('send').disabled);
  } finally {
    await win.happyDOM.close();
  }
});

test('离线图谱从资料台账逐项核对每条关系的来源，假设不冒充确诊', () => {
  const w = new Window();
  const root = w.document.createElement('main');
  const text = readFileSync(new URL('../dist/fault-atlas.html', import.meta.url), 'utf8');
  const match = text.match(/renderMap\(document.getElementById\('atlas'\),(\{.*\}),undefined,/);
  const data = JSON.parse(match[1]);
  renderMap(root, data, undefined, '', 'humidity');
  assert.match(root.textContent, /10047/);
  assert.match(root.textContent, /待证假设/);
  assert.match(root.textContent, /IEC 62740/);
  let paths = 0;
  for (const link of data.routes) {
    root.querySelector(`[data-map="route:${link.id}"]`).click();
    for (const id of link.locations) {
      root.querySelector(`[data-map="loc:${id}"]`).click();
      const detail = root.querySelector('.fm-proof');
      assert.ok(detail.textContent.includes(data.provenance.locations[id].boundary), id);
      assert.ok(detail.querySelector('a[href^="https://"]'));
      paths++;
    }
  }
  assert.equal(paths, 106);
  return w.happyDOM.close();
});

test('本地简答只说所问读数，空闲不推断弱光，激光器温度不能用柜温代替', () => {
  const sample = {
    at: t,
    diagnostics: {
      air_conditioner: { temperature_c: 23.1, humidity_percent: 0 },
      intensity: { state: 'idle' },
      laser: { overtemperature: false },
    },
  };
  const ctx = { records: [{ id: 'air_conditioner' }, { id: 'laser' }, { id: 'intensity' }] };
  const local = (q) =>
    localReply(q, ctx, sample, { summary: '独立异常记录' }, { text: '无关全机列表', refs: [] });
  assert.equal(local('柜温多少？').text, '柜内温度 23.1 ℃。');
  assert.doesNotMatch(local('激光器温度是多少？').text, /23.1/);
  assert.match(local('现在光谱强度弱吗？').text, /无法判断/);
  assert.match(local('湿度为什么一直是零？').text, /面板/);
  assert.doesNotMatch(local('湿度为什么一直是零？').text, /整机|列表|独立异常记录/);
});
