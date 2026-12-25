#!/usr/bin/env python3
"""Generate reproducible, synthetic half-hour windows. No hardware/network access."""
import argparse
import gzip
import json
from pathlib import Path
import subprocess

START = 1_800_000_000  # arbitrary aligned epoch; these are not real historical records
PORTS = {'rangefinder':'COM7', 'indicator':'COM8', 'laser':'COM10', 'motor':'COM11',
         'air_conditioner':'COM12','spectrometer':'USB'}


def sample(i, case):
    measuring = case == 'acquiring'
    disconnected = case == 'dropout' and 10 <= i < 16
    total = i * 60 if measuring else 0
    ports = ['COM'+str(n) for n in (1,2,3,4,5,6,7,8,10,11,12)]
    health = {dev:dict(configured=True, opened=True, endpoint=port, model='',note='')
              for dev,port in PORTS.items()}
    health['all_required_open'] = not disconnected
    health['summary'] = '设备已打开' if not disconnected else '电机端口离线'
    indicator = dict(intent='fault_red' if disconnected else 'ready_green',applied=True)
    gate = dict(allowed=not disconnected,armed=True,laser_readable=True,warnings=[],
                state='fault' if disconnected else ('acquiring' if measuring else 'ready'),
                blocked_by=['head_stop_unconfirmed'] if disconnected else [],
                detail='检测头未确认停机' if disconnected else '设备就绪')
    motor = dict(configured=True,opened=True,control_enabled=True,jog_ms=500,jog_requested=False,
                 stop_pending=False,stopped=True,jogging=False,direction='stopped',frequency_hz=0,
                 reference_hz=46.1,fault_code=0,input_word=0,communication_control=True)
    if disconnected:
        ports.remove('COM11')
        health['motor'].update(opened=False,note='模拟：端口未枚举')
        motor=dict(configured=True,opened=False,stopped=False,error='SU300 连接不可用')
    laser = dict(work_state=int(measuring),q_gate_open=measuring,interlock_1=True,interlock_2=True,
                 emergency_stop=False,overtemperature=False,fault_bits=0,discharge_counter=296058+total)
    air = dict(opened=True,temperature_c=(235+i%7)/10,humidity_percent=(420+i%5)/10,mode_code=1,
               power_on=True,cooling=True,heating=False,indoor_fan_on=True,outdoor_fan_on=True,
               alarms=[],fault=False)
    diag = dict(laser=laser,air_conditioner=air,motor=motor,
                rangefinder=dict(opened=True,distance_mm=521+i%3,confidence_percent=100-i%2,sample_counter=32499+60*i),
                spectrometer_channels=[dict(serial='TEST-AVS',name='TEST-AVS',pixels=2068,
                    wavelength_min_nm=188.87521362304688,wavelength_max_nm=1353.482421875)])
    stats=dict(available=True,running=measuring,laser_session_active=measuring,faulted=False,
               stop_confirmation='none',stop_error='',shots_captured=total,shots_failed=0,
               disk_writes_ok=total,disk_writes_failed=0,disk_backlog=0,last_error_code='',last_error_message='')
    status=dict(health=health,running=True,gate=gate,indicator=indicator,laser_running=measuring,
                stop_confirmation='none',stop_error='',log_records=24+total,
                prediction=dict(enabled=True,available=True,processing=False,completed=total,skipped_frames=0,
                                branch='test',state='idle',error_code='',ineligible=0,failed=0))
    settings=dict(readiness=dict(ready=True,summary='参数齐备'),groups={
        'laser':dict(complete=True,values=dict(discharge_current_a=80,discharge_delay_us=0,frequency_hz=1,
            min_discharges=1,pulse_width_us=200,q_delay_us=210,q_warmup_s=0,settle_timeout_ms=20000,emission_hold_ms=3000)),
        'spectrometer':dict(complete=True,values=dict(capture_timeout_ms=10000,integration_delay_ns=1280,integration_ms=1.05))})
    row=dict(at=START+i*60,ports=ports,status=status,diagnostics=diag,measurement=stats,
             stream=dict(frame_index=total,delivered_frames=total,dropped_frames=0,subscribers=1),settings=settings)
    if case=='dropout' and i==21:
        row.update(status=None,diagnostics=None,measurement=None,stream=None,settings=None,errors=['status: timeout'])
    return row


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('binary',type=Path)
    ap.add_argument('--out',type=Path,default=Path('target/telemetry-bench'))
    args=ap.parse_args();args.out.mkdir(exist_ok=True,parents=True)
    def run(*cmd):return subprocess.check_output([str(args.binary.resolve()),*cmd])
    for case in ['idle','acquiring','dropout']:
        frame=dict(schema='libs-dx.telemetry.v1',station='DEMO-01',start=START,
                   samples=[sample(i,case) for i in range(30)])
        path=args.out/f'{case}.json'
        path.write_text(json.dumps(frame,ensure_ascii=False,separators=(',',':')),encoding='utf-8')
        for fmt in ['ldx2','hex']:
            dest=args.out/f'{case}.{fmt}'
            dest.unlink(missing_ok=True)
            run('telemetry-convert','--frame',path,'--format',fmt,'--output',dest)
            restored=args.out/f'{case}-{fmt}-decoded.json';restored.unlink(missing_ok=True)
            run('telemetry-convert','--frame',dest,'--format','json','--output',restored)
            assert json.loads(restored.read_bytes()) == frame
        canonical=restored.read_bytes()
        result=json.loads(run('telemetry-bench','--frame',path))
        result.update(case=case,gzip_json_bytes=len(gzip.compress(canonical,compresslevel=1,mtime=0)))
        print(json.dumps(result,ensure_ascii=False),flush=True)
        (args.out/f'{case}.bench.json').write_text(json.dumps(result,indent=2)+'\n')


if __name__=='__main__':main()
