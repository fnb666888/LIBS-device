#!/usr/bin/env python3
"""LDX2 independent reference decoder: python3 decode.py acquiring.hex > frame.json"""
import argparse
import binascii
import copy
import csv
import json
import math
from pathlib import Path
import re
import struct
import sys

with Path(__file__).with_name('fields.csv').open(encoding='utf-8-sig', newline='') as f:
    KEYS = {int(row['id'], 16): row['key'] for row in csv.DictReader(f)}
SECTIONS = ('ports', 'status', 'diagnostics', 'measurement', 'stream', 'settings', 'errors')
MAX = 2 * 1024 * 1024


def check(ok, reason):
    if not ok:
        raise ValueError(reason)


class Reader:
    def __init__(self, body):
        self.body, self.pos = body, 0

    def take(self, n):
        i = self.pos
        self.pos += n
        check(self.pos <= len(self.body), '截断')
        return self.body[i:self.pos]

    def number(self, fmt):
        return struct.unpack('>'+fmt, self.take(struct.calcsize('>'+fmt)))[0]

    def string(self):
        return self.take(self.number('I')).decode('utf-8')

    def value(self, tag, old=None, depth=0):
        check(depth <= 32, '过深')
        if tag < 3:
            return (None, False, True)[tag]
        if tag <= 8:
            v = self.number('BHIQqd'[tag-3])
            check(math.isfinite(v), '非有限值')
            return v
        if tag == 9:
            return self.number('h') / 10
        if tag == 10:
            return self.number('H') / 100
        if tag == 11:
            return self.string()
        if tag == 12:
            return [self.value(self.number('B'), None, depth+1) for _ in range(self.number('H'))]
        check(tag in (13, 14), '无效类型')
        obj = {} if tag == 13 else old
        check(isinstance(obj, dict), '增量缺少基准')
        last = None
        for _ in range(self.number('H')):
            key_id = self.number('B')
            key = KEYS[key_id] if key_id else self.string()
            check(last is None or last < key, '键重复或未排序')
            last = key
            typ = self.number('B')
            if typ == 15:
                check(tag == 14 and key in obj, '删除标记错误')
                del obj[key]
            else:
                obj[key] = self.value(typ, obj.get(key), depth+1)
        return obj


def decode(data):
    if not data.startswith(b'LDX\x02'):
        data = binascii.unhexlify(data.strip())
    check(24 <= len(data) <= MAX, '长度错误')
    check(binascii.crc32(data[:-4]) == int.from_bytes(data[-4:], 'big'), 'CRC32 错误')
    r = Reader(data[:-4])
    magic, kind, count, slen, flags, start, plen = struct.unpack('>4sBBBBqI', r.take(20))
    check((magic,kind,flags) == (b'LDX\x02',1,0) and 1 <= count <= 30, '版本、类型、保留位或样本数错误')
    check(0 < start <= 253402300799-1800 and start % 1800 == 0, '窗口未对齐')
    station = r.take(slen).decode('ascii')
    check(re.fullmatch(r'[A-Za-z0-9_-]{1,64}', station) and r.pos+plen == len(r.body), '站号或长度错误')
    samples, previous_minute, budget = [], -1, MAX
    for i in range(count):
        delta, mask = struct.unpack('>HB', r.take(3))
        check(previous_minute < delta//60 < 30 and mask <= 127 and (i or mask == 127), '快照顺序或掩码错误')
        previous_minute = delta//60
        row = copy.deepcopy(samples[-1]) if i else {}
        row['at'] = start + delta
        for bit, key in enumerate(SECTIONS):
            if not mask & (1 << bit):
                continue
            if bit in (0, 6):
                row[key] = [r.string() for _ in range(r.number('H'))]
            else:
                row[key] = r.value(r.number('B'), row.get(key))
                check(row[key] is None or isinstance(row[key], dict), '快照分区错误')
        if not row.get('errors'):
            row.pop('errors', None)
            check(row['status'] is not None, '缺少失联说明')
        budget -= len(json.dumps(row, ensure_ascii=False, separators=(',', ':')).encode())
        check(budget >= 0, '参考工具展开上限 2 MiB')
        samples.append(row)
    check(r.pos == len(r.body), '多余字节')
    return dict(schema='libs-dx.telemetry.v1', station=station, start=start, samples=samples)


if __name__ == '__main__':
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('frame', type=Path)
    args = ap.parse_args()
    try:
        value = decode(args.frame.read_bytes())
    except (ValueError, KeyError, OSError, struct.error) as e:
        sys.exit('无法解码：'+str(e))
    sys.stdout.buffer.write((json.dumps(value,ensure_ascii=False,indent=2)+'\n').encode())
