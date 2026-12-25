import { copyFile, readFile, writeFile } from 'node:fs/promises';
// Export only the public engineering catalogue. No provider, site or telemetry files are read.
const [locations, links, script, css, kb, sources] = await Promise.all(
  [
    '../config/faults.psv',
    '../config/fault-links.psv',
    'dist/fault-map.js',
    'src/style.css',
    '../config/instrument.json',
    '../config/fault-sources.json',
  ].map((path) => readFile(path, 'utf8')),
);
const rows = (text) =>
  text
    .split(/\r?\n/)
    .filter((x) => x && !x.startsWith('#'))
    .map((x) => x.split('|'));
const faults = rows(locations).map(([id, group, keywords, location, cause, check]) => ({
  id,
  group,
  keywords,
  location,
  cause,
  check,
}));
const routes = rows(links).map(([id, title, rules, refs, locations, source, check]) => ({
  id,
  title,
  rules: rules === '-' ? [] : rules.split(' '),
  refs: refs.split(' '),
  locations: locations.split(' '),
  source,
  check,
}));
const json = JSON.stringify({
  faults,
  routes,
  provenance: JSON.parse(sources),
  version: JSON.parse(kb).version,
}).replaceAll('<', '\\u003c');
const html = `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>LIBS-DX · 故障定位图谱</title><style>${css}</style></head><body class="standalone"><div id="atlas"></div><script type="module">${script}\nrenderMap(document.getElementById('atlas'),${json},undefined,'',location.hash.slice(1)||'humidity');</script></body></html>`;
await Promise.all([
  copyFile('src/index.html', 'dist/index.html'),
  copyFile('src/style.css', 'dist/style.css'),
  writeFile('dist/fault-atlas.html', html),
]);
