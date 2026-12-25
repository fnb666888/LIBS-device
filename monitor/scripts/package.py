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
    args = ap.parse_args()
    if args.binary.read_bytes()[:2] != b'MZ':
        ap.error('A Windows executable is required')
    bundle = {'libs-dx.exe': args.binary}
    for path in ('config/libs-dx.toml', 'web/telemetry.html', 'README.md',
                 'docs/ldx2/fields.csv', 'docs/ldx2/decode.py', 'docs/ldx2/openapi.json'):
        bundle[path] = ROOT / path
    for script in ('install-monitor.ps1','run-monitor.ps1','open-monitor.ps1','install-viewer.ps1'):
        bundle[script] = ROOT / 'scripts' / script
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
