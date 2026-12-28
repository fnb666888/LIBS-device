"""Windows integration test: python test_resident_feed.py <businessd.exe>. No devices or Qt."""
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import uuid


def run(exe, root):
    pipe = r'\\.\pipe\libs-test-feed-' + uuid.uuid4().hex
    cfg = json.loads(subprocess.check_output([exe, '--print-default-config'], cwd=root))
    for name in ('laser', 'motor', 'spectrometer', 'indicator', 'rangefinder', 'air_conditioner'):
        cfg[name]['enabled'] = False
    (root / 'offline.json').write_text(json.dumps(cfg))
    data = root / 'data'
    data.mkdir()
    (data / 'inspection.hold').write_text('test')
    loopback = '127.0.0.1'
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as reserve:
        reserve.bind((loopback, 0))
        address = reserve.getsockname()
    settings = dict(layout_version=4, automatic=True, feed_mode='events', listen_ipv4=loopback,
                    source_ipv4=loopback, port=address[1], ttl_ms=5000, a_side='left')
    (data / 'inspection.json').write_text(json.dumps(settings))

    def rpc(command, action=None, **args):
        if action:
            args['action'] = action
        with open(pipe, 'r+b', buffering=0) as stream:
            stream.write((json.dumps(dict(command=command, args=args)) + '\n').encode())
            result = json.loads(stream.readline())
        assert result['ok'], result.get('error_code')
        return result['payload']

    def status():
        state = rpc('inspection', 'status')
        assert not state['active'] and state['phase'] == 'idle'
        return state['feed_input']

    def event(belt, edge, mask, count):
        msg = dict(station_id=cfg['station_id'], test=True, sent_ms=time.time_ns() // 1_000_000,
                   belt=belt, event=edge)
        sender.sendto(json.dumps(msg).encode(), address)
        ack = json.loads(sender.recv(1024))
        assert ack == dict(ack=edge, belt=belt, sent_ms=msg['sent_ms'], mask=mask,
                           preview=True, count=count), ack
        time.sleep(.09)
        assert status()['feed_mask'] == mask

    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sender:
        sender.settimeout(2)
        sender.bind((loopback, 0))
        for iteration in range(2):
            proc = subprocess.Popen([exe, '--config', 'offline.json', '--pipe', pipe], cwd=root,
                                    stdout=subprocess.DEVNULL)
            try:
                for _ in range(100):
                    assert proc.poll() is None
                    try:
                        view = status()
                        break
                    except OSError:
                        time.sleep(.1)
                else:
                    raise TimeoutError('test daemon unavailable')
                assert view['listening'] and view['preview'] and view['feed_mask'] == -1
                if iteration:
                    event('B', 'start', 2, 1)
                    event('B', 'end', 0, 2)
                    print('Restart: saved endpoint listening, no stale occupancy')
                    break
                event('A', 'start', 1, 1)
                settings['empty_1_mm'] = 525
                rpc('calibration', 'save', config=settings)
                rpc('calibration', 'unlisten')  # older clients send this on page exit
                time.sleep(32)  # no UI, no polling; longer than the retired preview lease
                event('B', 'start', 3, 2)
                event('A', 'end', 2, 3)
                event('B', 'end', 0, 4)
                for n in range(5, 11):
                    event('A', 'start' if n % 2 else 'end', n % 2, n)
                history = status()['history']
                assert [r['count'] for r in history] == list(range(3, 11))
                assert all(r['ack_sent'] and r['preview'] and r['test'] for r in history)
                assert not rpc('measurement_status')['running']
                event('A', 'start', 1, 11)
                print('No Qt: save, legacy close, 32 s silence, A/B events, history and ACKs passed')
            finally:
                if proc.poll() is None:
                    try:
                        rpc('shutdown')
                        assert proc.wait(10) == 0
                    finally:
                        if proc.poll() is None:
                            proc.kill()
                            proc.wait()


if __name__ == '__main__':
    if os.name != 'nt':
        raise SystemExit('Windows only')
    with tempfile.TemporaryDirectory(prefix='libs-feed-check-') as temp:
        run(Path(sys.argv[1]).resolve(), Path(temp))
