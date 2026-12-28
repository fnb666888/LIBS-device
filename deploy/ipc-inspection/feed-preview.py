"""Send exactly one test-only feed event and wait for the calibration listener's receipt."""
import argparse
import json
import socket
import time

parser = argparse.ArgumentParser(description='向工控机联调窗口发送一条来料开始或结束事件')
parser.add_argument('ipc', help='工控机 IPv4')
parser.add_argument('station', help='联调页显示的仪器站号')
parser.add_argument('belt', choices=['A', 'B'])
parser.add_argument('event', choices=['start', 'end'])
parser.add_argument('--port', type=int, default=45130)
parser.add_argument('--source', help='发送端本机 IPv4')
parser.add_argument('--clock-ms', type=int, default=0, help='测试包时间补偿，单位毫秒')
args = parser.parse_args()
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sender:
    if args.source:
        sender.bind((args.source, 0))
    sender.connect((args.ipc, args.port))
    sender.settimeout(3)
    packet = {'station_id': args.station, 'sent_ms': time.time_ns() // 1_000_000 + args.clock_ms,
              'test': True, 'belt': args.belt, 'event': args.event}
    sender.send(json.dumps(packet).encode('utf-8'))
    try:
        ack = json.loads(sender.recv(1024))
    except (OSError, ValueError) as e:
        raise SystemExit(f'已发一包，未收到有效回执，未重发：{e}') from e
    if not (ack.get('preview') is True and ack.get('sent_ms') == packet['sent_ms']
            and ack.get('belt') == args.belt and ack.get('ack') == args.event):
        raise SystemExit('回执不匹配')
    print('工控机已确认', ack)
