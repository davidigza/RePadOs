"""Summarize exactly one bench.py JSONL run, with optional unrelated serial lines."""
import argparse
import json
from pathlib import Path
from bench import assess, valid_record


def summarize(lines):
    messages = []
    for line in lines:
        if not line.lstrip().startswith('{'):
            continue
        entry = json.loads(line)
        if isinstance(entry, dict) and 'event' in entry:
            messages.append(entry)
    if not messages or messages[0]['event'] != 'launch' or messages[-1]['event'] != 'summary':
        raise ValueError('incomplete run')
    seconds = messages[0]['seconds']
    if (seconds not in (8,600) or messages[-1]['seconds'] != seconds
            or sum(r['event'] == 'launch' for r in messages) != 1
            or sum(r['event'] == 'summary' for r in messages) != 1):
        raise ValueError('expected one run')
    data = [r for r in messages[1:-1] if r['event'] != 'guest']
    samples = [r for r in messages if r['event'] == 'guest']
    if (len(samples) < 2 or not all(valid_record(r) for r in data)
            or [r['event'] for r in data] != ['ready','eme','clip','clip','done']):
        raise ValueError('missing or malformed evidence')
    first, last = samples[0], samples[-1]
    delta = {key: last[key] - first[key] for key in ['cpuTicks', 'idleTicks', 't']}
    if delta['t'] <= 0 or delta['cpuTicks'] <= 0 or not 0 <= delta['idleTicks'] <= delta['cpuTicks']:
        raise ValueError('invalid sampling interval')
    resources = {
        'sampledSeconds': round(delta['t'], 2),
        'minAvailableMiB': min(r['MemAvailableKiB'] for r in samples)/1024,
        'maxUsedSwapMiB': max(r['SwapTotalKiB'] - r['SwapFreeKiB'] for r in samples)/1024,
        'guestCpuBusyPct': round(100*(1 - delta['idleTicks']/delta['cpuTicks']),2),
    }
    for key in ('cpuSomeUs', 'memorySomeUs', 'oomKills'):
        resources[key] = last[key] - first[key] if key in first and key in last else None
    clips = []
    for d in data[2:4]:
        clips.append({
            'height':d['height'], 'wallSeconds':d['elapsedMs']/1000,
            'mediaSeconds': d['mediaTime'], 'frames':d['total'], 'dropped':d['dropped'],
            'droppedPct': round(100*d['dropped']/d['total'],3) if d['total'] else None,
            'waitEvents':d['waits'], 'audioSignalPeak': d['peak']
        })
    return {'secondsPerClip':seconds, 'chrome':messages[0]['chrome'], 'guest':resources,
            'clearSignal':assess(data,seconds), 'eme':data[1]['status'], 'clips':clips,
            'licensedPlayback':'untested'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('log',type=Path)
    args = parser.parse_args()
    with args.log.open() as f:
        print(json.dumps(summarize(f),indent=2))
