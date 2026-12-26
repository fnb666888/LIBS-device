#!/usr/bin/env python3
"""Build a distributable Windows monitor bundle from an explicit file allowlist."""
import argparse
import hashlib
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED

ROOT = Path(__file__).resolve().parents[1]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('binary', type=Path, help='Release libs-dx.exe for Windows x64')
    ap.add_argument('output', type=Path)
    ap.add_argument('--desktop', type=Path, required=True, help='Deployed Qt desktop directory')
    args = ap.parse_args()
    if args.binary.read_bytes()[:2] != b'MZ':
        ap.error('A Windows executable is required')
    bundle = {'libs-dx.exe': args.binary}
    for path in ('config/libs-dx.toml', 'config/instrument.json', 'config/faults.psv', 'config/fault-links.psv', 'config/fault-sources.json', 'README.md',
                 'docs/diagnostic-evaluation.md', 'docs/ldx2/fields.csv', 'docs/ldx2/decode.py', 'docs/ldx2/openapi.json'):
        bundle[path] = ROOT / path
    for script in ('install-monitor.ps1','run-monitor.ps1','open-monitor.ps1','install-viewer.ps1'):
        bundle[script] = ROOT / 'scripts' / script
    bundle['fault-atlas.html'] = ROOT / 'webapp' / 'dist' / 'fault-atlas.html'
    for name in ('index.html','style.css','main.js','evidence.js','fault-map.js'):
        bundle['workspace/' + name] = ROOT / 'webapp' / 'dist' / name
    for name in ('libs-dx-agent.exe','WebView2Loader.dll','libs-dx-monitor.exe','Qt6Core.dll','Qt6Gui.dll','Qt6Network.dll','Qt6Widgets.dll','platforms/qwindows.dll'):
        bundle['desktop/' + name] = args.desktop / name
    for name in ('libc++.dll','libunwind.dll','libwinpthread-1.dll','libgcc_s_seh-1.dll','libstdc++-6.dll'):
        if (args.desktop / name).is_file():
            bundle['desktop/' + name] = args.desktop / name
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with ZipFile(args.output, 'w', compression=ZIP_DEFLATED) as archive:
        manifest = []
        for name, path in bundle.items():
            content = path.read_bytes()
            archive.writestr(name, content)
            manifest.append(f'{hashlib.sha256(content).hexdigest()}  {name}')
        archive.writestr('SHA256SUMS.txt', '\n'.join(manifest)+'\n')
    print(args.output, args.output.stat().st_size, 'bytes')


if __name__=='__main__':
    main()
