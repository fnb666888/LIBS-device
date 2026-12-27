"""Send test-only occupancy snapshots to the IPC calibration page (v3)."""
import argparse
import json
import socket
import time

parser = argparse.ArgumentParser(description='向工控机的标定窗口发送测试来料包（默认连续 10 秒）')
parser.add_argument('ipc', help='工控机的 VPN IPv4')
parser.add_argument('station', help='联调页显示的仪器站号')
parser.add_argument('belts', choices=['none', 'A', 'B', 'C', 'AB', 'AC', 'BC', 'ABC'])
parser.add_argument('--port', type=int, default=45130)
parser.add_argument('--seconds', type=int, default=10)
parser.add_argument('--source', help='选择发送端本机的 IPv4 地址')
args = parser.parse_args()
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sender:
    if args.source:
        sender.bind((args.source, 0))
    for i in range(args.seconds):
        packet = {'station_id':args.station, 'sent_ms':time.time_ns() // 1_000_000,
                  'test':True, **{k:k in args.belts for k in 'ABC'}}
        sender.sendto(json.dumps(packet).encode('utf-8'), (args.ipc,args.port))
        print(packet['sent_ms'], args.belts, 'test')
        if i+1 < args.seconds:
            time.sleep(1)
