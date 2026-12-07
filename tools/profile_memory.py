#!/usr/bin/env python3
"""Linux PSS and DRM fdinfo sampling, outside the game render thread."""
import argparse
import csv
import pathlib
import subprocess
import time
import sys

PROC = pathlib.Path('/proc')


def read_text(path):
    try:
        return path.read_text()
    except (OSError, UnicodeError):
        return ''


def descendants(pid):
    seen = {pid}
    todo = [pid]
    while todo:
        p = todo.pop()
        for task in (PROC / str(p) / 'task').glob('*/children'):
            for child in read_text(task).split():
                if child.isdigit() and int(child) not in seen:
                    seen.add(int(child))
                    todo.append(int(child))
    return seen - {pid}


def kib_fields(text):
    result = {}
    for line in text.splitlines():
        key, sep, value = line.partition(':')
        parts = value.split()
        if sep and len(parts) == 2 and parts[0].isdigit() and parts[1] in ('kB', 'KiB'):
            result[key] = int(parts[0])
    return result


def process_memory(pid):
    d = kib_fields(read_text(PROC / str(pid) / 'smaps_rollup'))
    private = d['Private_Clean'] + d['Private_Dirty'] if 'Private_Clean' in d and 'Private_Dirty' in d else None
    return [d.get('Rss'), d.get('Pss'), private, d.get('SwapPss')]


def sum_known(rows, width):
    if not rows:
        return [0] * width
    return [sum(r[i] for r in rows) if all(r[i] is not None for r in rows) else None for i in range(width)]


def drm_memory(pids):
    clients = {}
    devices = set()
    for pid in pids:
        for path in (PROC / str(pid) / 'fdinfo').glob('*'):
            raw = read_text(path)
            fields = dict(line.split(':', 1) for line in raw.splitlines() if ':' in line)
            if 'drm-client-id' not in fields:
                continue
            device = fields.get('drm-pdev', '').strip()
            if not device:
                try:
                    device = str((PROC / str(pid) / 'fd' / path.name).stat().st_rdev)
                except OSError:
                    continue
            clients[(device, fields['drm-client-id'].strip())] = kib_fields(raw)
            if ':' in device:
                devices.add(device)
    keys = ['drm-resident-vram', 'drm-total-vram', 'drm-shared-vram', 'drm-resident-gtt', 'drm-total-gtt']
    rows = [[d.get(k) for k in keys] for d in clients.values()]
    global_used = []
    for device in devices:
        v = read_text(pathlib.Path('/sys/bus/pci/devices') / device / 'mem_info_vram_used').strip()
        global_used.append(int(v)//1024 if v.isdigit() else None)
    return (sum_known(rows, len(keys)) if rows else [None]*len(keys),
            sum(global_used) if global_used and all(v is not None for v in global_used) else None)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', required=True, type=pathlib.Path)
    parser.add_argument('--interval', type=float, default=1.0)
    parser.add_argument('command', nargs=argparse.REMAINDER)
    args = parser.parse_args()
    cmd = args.command[1:] if args.command[:1] == ['--'] else args.command
    if not cmd or not args.interval >= 0.2 or not args.interval < float('inf'):
        parser.error('provide a command and a finite interval >= 0.2 seconds')
    if not PROC.is_dir():
        parser.error('Linux /proc required')
    with args.output.open('x', newline='') as out:
        w = csv.writer(out)
        w.writerow(['elapsed_s', 'pid', 'children', 'client_rss_kib', 'client_pss_kib',
                    'client_private_kib', 'client_swap_pss_kib', 'children_rss_kib', 'children_pss_kib',
                    'children_private_kib', 'children_swap_pss_kib', 'drm_resident_vram_kib',
                    'drm_total_vram_kib', 'drm_shared_vram_kib', 'drm_resident_gtt_kib', 'drm_total_gtt_kib',
                    'global_device_vram_used_kib'])
        child = subprocess.Popen(cmd)
        start = time.monotonic()
        try:
            while child.poll() is None:
                before = time.monotonic()
                children = descendants(child.pid)
                drm, global_used = drm_memory(children | {child.pid})
                w.writerow([f'{before-start:.3f}', child.pid, len(children),
                            *process_memory(child.pid), *sum_known([process_memory(p) for p in children], 4),
                            *drm, global_used])
                out.flush()
                time.sleep(max(0, args.interval - (time.monotonic() - before)))
        except KeyboardInterrupt:
            # SIGINT also reaches the foreground child in the same terminal group.
            child.wait()
            return 130
        return child.wait()


if __name__ == '__main__':
    sys.exit(main())
