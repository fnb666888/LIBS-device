#!/usr/bin/env python3
"""Loopback integration test. Unix only. Never connects to hardware or cloud services."""
import argparse
import http.server
import json
import os
from pathlib import Path
import secrets
import socket
import socketserver
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
queries, prompts = [], []


def sample_payloads():
    health = {k: {'configured': True, 'opened': True} for k in
              ('laser', 'indicator', 'rangefinder', 'motor', 'spectrometer', 'air_conditioner')}
    return {
        'status': {'health': health, 'running': True, 'gate': {'state': 'ready', 'allowed': True},
                   'indicator': {'intent': 'ready_green', 'applied': True},
                   'prediction': {'enabled': True, 'latest': 'EXCLUDE_LARGE_MODEL_RESULTS'}},
        'device_diagnostics': {
            'motor': {'stopped': True, 'fault_code': 0, 'frequency_hz': 0},
            'rangefinder': {'sample_counter': 322, 'distance_mm': 128, 'confidence_percent': 94},
            'laser': {'interlock_1': True, 'interlock_2': True, 'fault_bits': 0,
                      'emergency_stop': False, 'overtemperature': False, 'work_state': 0,
                      'q_gate_open': False, 'discharge_counter': 237},
            'air_conditioner': {'temperature_c': 26.5, 'humidity_percent': 42, 'mode_code': 1,
                                'fault': False, 'alarms': []},
            'spectrometer_channels': [{'serial': 'TEST-AVS', 'pixels': 1024,
                                       'wavelength_min_nm': 203.86, 'wavelength_max_nm': 1083.03}]},
        'measurement_status': {'available': True, 'running': False, 'faulted': False, 'shots_failed': 0},
        'spectrum_stream': {'frame_index': 30, 'dropped_frames': 0},
        'param_get': {'readiness': {'ready': True}, 'groups': {'test': {'values': {'test': 1}}}}}


class Business(socketserver.StreamRequestHandler):
    def handle(self):
        req = json.loads(self.rfile.readline())
        queries.append((req['command'], req['args']))
        answer = {'ok': True, 'payload': sample_payloads()[req['command']]}
        self.wfile.write((json.dumps(answer) + '\n').encode())


class Model(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args): pass

    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        prompt = json.loads(request['messages'][1]['content'])
        prompts.append(prompt)
        if '模拟中断' in prompt['question']:
            self.send_error(503)
            return
        result = {'rankings': {'vfd.VFD_FAULT':['M01','M08','M07']},'paragraphs': [
            {'text': '柜内温度 26.5 ℃。', 'cites': ['air_conditioner']},
            {'text': '错误测量 9021 ℃。', 'cites': ['air_conditioner']},
            {'text':'设备已经故障。','cites':['kb:laser']},
            {'text': '未登记的来源。', 'cites': ['absent']}]}
        if '反例混合' in prompt['question']:
            result['paragraphs'] += [
                {'text':'激光器内部温度为 26.5 ℃。','cites':['air_conditioner']},
                {'text':'外触发成功。','cites':['gate']},
                {'text':'湿度探头已损坏。','cites':['air_conditioner']},
                {'text':'当前变频器无故障。','cites':['history']}]
        body = json.dumps({'choices': [{'finish_reason': 'stop', 'message': {
            'content': json.dumps(result)}}]}).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def until(test):
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        try:
            result = test()
            if result:
                return result
        except (OSError, ValueError):
            pass
        time.sleep(.12)
    raise TimeoutError('test condition not reached')


def run(binary, tmp):
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        address = '127.0.0.1:%s' % sock.getsockname()[1]
    base = 'http://' + address
    upload, viewer = secrets.token_hex(24), secrets.token_hex(24)
    ipc = str(tmp / 'test.sock')
    services = (socketserver.UnixStreamServer(ipc, Business), http.server.ThreadingHTTPServer(('127.0.0.1', 0), Model))
    for srv in services:
        threading.Thread(target=srv.serve_forever, daemon=True).start()
    cfg = tmp / 'test.toml'
    original = (ROOT / 'config/libs-dx.toml').read_text()
    settings = original.split('[s2]')[0]
    cfg.write_text(settings + f'''[s2]
enabled=true
allow_data_send=true
endpoint="http://127.0.0.1:{services[1].server_port}/mock"
model="local-test-double"
''')
    env = dict(os.environ, LIBS_DX_SOCKET=ipc, LIBS_DX_LISTEN=address, LIBS_DX_SERVER=base,
               LIBS_DX_STATION='demo', LIBS_DX_WIRE='ldx2', LIBS_DX_TOKEN=upload, LIBS_DX_VIEW_TOKEN=viewer,
               DEEPSEEK_API_KEY='test-only-not-a-real-key', NO_PROXY='127.0.0.1',no_proxy='127.0.0.1')
    processes = []
    def start(cmd):
        proc = subprocess.Popen([binary, cmd, '--config', cfg], env=env, cwd=tmp)
        processes.append(proc)
        return proc
    def stop(proc):
        proc.terminate()
        proc.wait(timeout=5)
    def call(path, data=None, key=viewer, expected=200, mime='application/json'):
        body = json.dumps(data).encode() if data is not None and not isinstance(data, bytes) else data
        req = urllib.request.Request(base + path, data=body,
                                     headers={'Authorization': 'Bearer ' + key, 'Content-Type': mime})
        try:
            with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(req, timeout=3) as resp:
                assert expected == resp.status
                return json.load(resp)
        except urllib.error.HTTPError as e:
            assert e.code == expected, (path, e, e.read())
    root = tmp / 'data/telemetry/demo'
    try:
        sender = start('telemetry-send')
        live = until(lambda: next((root / 'outbox').glob('*.json'), None))
        f = json.loads(live.read_bytes())
        stop(sender)
        assert len(queries) == 5 and queries[1] == ('device_diagnostics', {'action': 'read'})
        assert queries[3] == ('spectrum_stream', {'action': 'status'})
        assert 'EXCLUDE_LARGE_MODEL_RESULTS' not in json.dumps(f)
        captures = tmp/'captures'
        captures.mkdir()
        env['LIBS_DX_CAPTURES']=str(captures)
        old_ms = 1000*(f['start']-1800)
        spectral = json.dumps({'scan_groups':[{'shot_id':1,'channels':[{'serial':'TEST-AVS', 'pixels':3, 'wavelength_nm':[200,300,400], 'counts':[2,3,4]}]}]}).encode()
        (captures/f'cap_demo_t{old_ms}_shot1.json').write_bytes(spectral)
        (captures/f'cap_demo_belt-1_t{old_ms+1}').write_bytes(spectral)
        (captures/f'cap_other_t{old_ms+2}_shot1.json').write_bytes(spectral)
        (captures/f"cap_demo_t{1000*f['start']}_shot1.json").write_bytes(spectral)
        # Advance a synthetic, persisted window without waiting half an hour.
        f['start'] -= 1800
        t = f['start']
        f['samples'] = [dict(f['samples'][0], at=t+60*i) for i in range(30)]
        f['samples'] = json.loads(json.dumps(f['samples']))
        f['samples'][19]['diagnostics']['motor']['fault_code'] = 2
        closed = root / f'outbox/{t}.json'
        closed.write_text(json.dumps(f))
        sender = start('telemetry-send')
        until(lambda: len(queries) >= 10)
        stop(sender)
        assert closed.exists(), 'unsent frame was lost'
        server = start('telemetry-watch')
        until(lambda: call('/v1/status'))
        call('/v1/status', key=upload, expected=401)
        call('/v1/frames', f, key=viewer, expected=401)
        call('/v1/frames', dict(f, station='other'), key=upload, expected=400)
        call('/v1/frames', dict(f, schema='unknown'), key=upload, expected=400)
        call('/v1/frames', dict(f, samples=[f['samples'][0]]*2), key=upload, expected=400)
        sender = start('telemetry-send')
        until(lambda: not closed.exists())
        until(lambda: (root/'preview.json').exists())
        call('/v1/captures', expected=404)
        call(f'/v1/captures/{old_ms}_1',json.loads(spectral),key=upload,expected=404)
        assert not (root/'captures').exists()
        assert not (root/'spectra-sent.json').exists()
        stop(sender)
        until(lambda: call('/v1/status').get('cloud'))
        state = call('/v1/status')
        assert state['report']['state']=='recovered' and 'vfd.VFD_FAULT' in state['report']['issues']
        assert state['cloud']['rejected']==3 and len(state['cloud']['paragraphs'])==1
        assert call('/v1/frames', f, key=upload)['duplicate']
        call('/v1/frames', dict(f, samples=f['samples'][1:]), key=upload, expected=409)
        source = tmp / 'v1.json'; source.write_text(json.dumps(f))
        encoded = tmp / 'v2.ldx2'
        subprocess.check_output([binary,'telemetry-convert','--frame',source,'--format','ldx2',
                                 '--output',encoded,'--config',cfg],env=env)
        packet = encoded.read_bytes()
        req=urllib.request.Request(base+'/v1/packets/'+str(t),headers={'Authorization':'Bearer '+viewer})
        with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(req,timeout=3) as resp:
            assert resp.read()==packet
        mime = 'application/vnd.libs-dx.v2'
        assert call('/v1/frames',packet.hex().encode(),key=upload,mime=mime+'+hex')['duplicate']
        call('/v1/frames',packet[:-1]+bytes([packet[-1]^1]),key=upload,mime=mime,expected=400)
        call('/v1/frames',packet,key=viewer,mime=mime,expected=401)
        call('/v1/frames',packet,key=upload,mime='application/xml',expected=415)
        assert call('/v1/frames/'+str(t)) == f
        call('/v1/ask',{'start':t,'question':'核对','evidence_ids':['does-not-exist']},expected=400)
        reading=call('/v1/ask',{'start':t,'question':'柜温多少？'})
        assert reading['mode']=='reading' and reading['paragraphs']==[{'text':'柜内温度 26.5 ℃。','cites':['air_conditioner']}]
        assert len(prompts)==1 and reading['investigations']==[]
        ask = call('/v1/ask', {'start':t,'question':'柜内温度是多少？','evidence_ids':['air_conditioner','fault:O02']})
        assert 'fault:O02' in prompts[1]['question'] and any(r['id']=='fault:O02' for r in prompts[1]['records'])
        call('/',expected=404)
        assert ask['frame_id']==state['cloud']['frame_id'] and ask['rejected']==3
        assert len(prompts)==2
        context=call(f'/v1/context?start={t}')
        assert len(call('/v1/knowledge')['faults'])>=60
        assert context['investigations'][0]['top3'][0]['id']=='M01'
        assert ask['investigations']==[] and 'issue:vfd.VFD_FAULT' not in str(prompts[1]['records'])
        assert state['cloud']['investigations'][0]['source']=='model'
        assert [x['id'] for x in state['cloud']['investigations'][0]['top3']]==['M01','M08','M07']
        call('/v1/context',key=upload,expected=401)
        call('/v1/context?start=1',expected=404)
        assert call('/v1/analysis',{'start':t})['frame_id']==state['report']['id']
        for prompt in (prompts[0],prompts[2]):
            rows={r['id']:r['text'] for r in prompt['records']}
            assert 'interlock_1/2=true' in rows['kb:laser']
            assert 'SU300' in rows['kb:motor'] and '布防' in rows['kb:sequence']
            assert 'TEST-AVS' in rows['spectrometer_channels']
            assert 'fault:M01' in rows and 'history' in rows and 'issue:vfd.VFD_FAULT' in rows
            assert 'wavelength_nm' not in rows['intensity'] and 'scan_groups' not in str(rows)
            assert 'EXCLUDE_LARGE_MODEL_RESULTS' not in str(rows)
        assert call('/v1/ipc')['fresh'] is False
        host = {'station':'demo','at':int(time.time()),'ipc':{'hostname':'DUMMY','businessd_reachable':True,'cpu_pct':4}}
        call('/v1/ipc',host,key=viewer,expected=401)
        assert call('/v1/ipc',host,key=upload)['accepted']
        assert call('/v1/ipc')['fresh'] and call('/v1/ipc')['ipc']['hostname']=='DUMMY'
        assert not call('/v1/status?current=1')['fresh']
        sample=json.loads(json.dumps(f['samples'][-1]))
        sample['at']=host['at']+1
        sample['diagnostics']['ipc']=host['ipc']
        sample['diagnostics']['air_conditioner']['temperature_c']=28.7
        sample['status']['inspection']={'phase':'idle','position_state':'unknown','feed_mask':-1}
        call('/v1/ipc',dict(host,at=sample['at'],sample=sample),key=upload)
        current=call('/v1/status?current=1')
        assert current['fresh'] and current['report']['latest']['at']==sample['at']
        assert current['report']['missing_minutes']==0
        assert current['report']['id']==call('/v1/context?live_at='+str(sample['at']))['frame_id']
        assert '28.7' in call('/v1/ask',{'question':'现在柜温多少？'})['paragraphs'][0]['text']
        assert '已停用' in call('/v1/ask',{'question':'巡检状态','live_at':sample['at']})['paragraphs'][0]['text']
        call('/v1/ask',{'question':'距离多少','live_at':sample['at']-1},expected=409)
        assert call('/v1/status')['report']==state['report']
        assert call('/v1/cases')['items']==[]
        call('/v1/model-provider',key=viewer,expected=404)
        assert json.loads(ask['sources']['air_conditioner'])['temperature_c']==26.5
        assert '柜内温度 26.5' not in prompts[1]['question']
        follow=call('/v1/ask',{'start':t,'question':'那为什么是零？','previous_questions':['湿度是多少？'],'previous_answers':['湿度读数为零。']})
        assert follow['mode']=='physics' and '42% RH' in follow['assessment']['finding']
        continued=call('/v1/ask',{'start':t,'question':'它在上个时段有变化吗？','previous_questions':['柜温多少？'],'previous_answers':['柜内温度 26.5 ℃。']})
        assert '柜温多少' in prompts[-1]['question'] and '柜内温度 26.5' in prompts[-1]['question']
        assert follow['investigations']==[] and follow['frame_id']==reading['frame_id']
        mixed=call('/v1/ask',{'start':t,'question':'柜温和电机输出频率有什么关系？'})
        assert {'motor','air_conditioner'}<={r['id'] for r in prompts[-1]['records']}
        audit=call('/v1/ask',{'start':t,'question':'反例混合：整机诊断'})
        assert len(audit['conflicts'])==4 and len(audit['paragraphs'])==1,audit
        assert audit['paragraphs'][0]['text']=='柜内温度 26.5 ℃。'
        count=len(prompts)
        focus=call('/v1/ask',{'start':t,'question':'测距仪置信度能证明在焦点吗？'})
        assert focus['assessment']['id']=='range_focus' and '128 mm' in focus['assessment']['finding']
        assert focus['sample_at']==f['samples'][-1]['at'] and len(prompts)==count
        assert set(focus['assessment']['cites'])==set(focus['sources'])
        failure=call('/v1/ask',{'start':t,'question':'模拟中断：光谱弱光的常见原因有哪些？'})
        assert len(failure['related'])>=3 and failure['related'][0]['id'].startswith('O')
        assert failure['fallback'] and failure['summary']==state['report']['summary']
        assert any(row['id']=='issue:vfd.VFD_FAULT' for row in prompts[0]['records'])
        stop(server)
        server = start('telemetry-watch')
        assert until(lambda: call('/v1/status'))['report']==state['report']
        assert call('/v1/frames',f,key=upload)['duplicate']
        late = json.loads(json.dumps(f));late['start'] -= 3600
        for s in late['samples']: s['at'] -= 3600
        assert call('/v1/frames',late,key=upload)['accepted']
        assert call('/v1/status')['report']['start']==t
        assert call('/v1/history')['windows']==[t,t-3600]
        assert all(x['missing'] for x in json.loads(next(x['text'] for x in call('/v1/context?start='+str(t-3600))['records'] if x['id']=='history')))
        raw = tmp / 'frame.json'; raw.write_text(json.dumps(f))
        decoded = json.loads(subprocess.check_output([binary,'telemetry-decode','--frame',raw,'--config',cfg],env=env))
        assert decoded['issues']==state['report']['issues']
        print('PASS: businessd → offline spool → authenticated recovery → automatic review + Q&A → restart + late replay')
    finally:
        for proc in processes:
            if proc.poll() is None: stop(proc)
        for srv in services:
            srv.shutdown();srv.server_close()


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary',type=Path)
    opts=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='dx-',dir='/tmp') as temp:
        run(opts.binary.resolve(),Path(temp))
