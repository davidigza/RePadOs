#!/usr/bin/env python3
"""Read-only, dependency-free RePadOS log summarizer (Python 3.9+)."""
import argparse
import json
import re
from collections import Counter, deque
from pathlib import Path

ANSI = re.compile(r'\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07]*(?:\x07|\x1b\\)')
ERROR = re.compile(r'Traceback|\b(?:ERROR|FAIL(?:ED)?|BLOCKED|PANIC|FATAL|UNVERIFIED|PARTIAL)\b|\b\w+Error:|\b\w+Exception:', re.I)
END = re.compile(r'\bEXIT=(-?\d+)\s+(PASS|FAIL)\b')
MARKER = re.compile(r'^[A-Z][A-Z0-9_]{5,}_(?:PASS|FAIL|BLOCKED|PARTIAL)$')

def analyze(path):
    errors, markers, clips = deque(maxlen=5), deque(maxlen=8), deque(maxlen=4)
    counts = Counter(); exit_code = None; terminal = None; task = None
    mem_min = None; oom = None; summary = {}; integration = None; duration = None
    with path.open(encoding='utf-8', errors='replace') as f:
        for raw in f:
            line = ANSI.sub('', raw).strip()
            counts['lines'] += 1
            if line.startswith('TASK '): task = line[5:][:100]
            m = END.search(line)
            if m and line.startswith('END '):
                exit_code, terminal = int(m[1]), m[2]
                d = re.search(r'duration_s=([\d.]+)', line)
                if d: duration = float(d[1])
            if MARKER.fullmatch(line): markers.append(line)
            if line.startswith('PIN_OK '): counts['pin_ok_observations'] += 1
            if line.startswith('PIN_FAIL '): counts['pin_fail_observations'] += 1
            if ERROR.search(line):
                counts['error_matches'] += 1
                if not line.startswith(('COMMAND ', 'RECIPE ')): errors.append(line[:220])
            if line == 'INTEGRATION_UNVERIFIED': integration = 'UNVERIFIED'
            if not line.startswith('{'): continue
            try: obj = json.loads(line)
            except ValueError: continue
            if not isinstance(obj, dict): continue
            event = obj.get('event')
            if event == 'guest':
                v = obj.get('MemAvailableKiB')
                if isinstance(v, (int,float)): mem_min = v if mem_min is None else min(mem_min,v)
                v = obj.get('oomKills')
                if isinstance(v,(int,float)): oom = v if oom is None else max(oom,v)
            elif event == 'clip':
                clip = {k:obj[k] for k in ('height','actual','mediaTime','total','decoded','dropped','waits','audioRunning') if k in obj}
                if isinstance(obj.get('total'),(int,float)) and obj['total']>0 and isinstance(obj.get('dropped'),(int,float)):
                    clip['dropped_pct'] = round(100*obj['dropped']/obj['total'],2)
                clips.append(clip)
            elif event == 'summary':
                summary.update({k:obj[k] for k in ('clearSignal','emeAccess','licensedPlayback','seconds') if k in obj})
    status = 'UNVERIFIED'
    if terminal == 'FAIL' or (exit_code is not None and exit_code != 0): status = 'FAIL'
    elif counts['pin_fail_observations'] or any(m.endswith('_FAIL') for m in markers): status = 'FAIL'
    elif any(m.endswith('_BLOCKED') for m in markers): status = 'BLOCKED'
    elif terminal == 'PASS' or any(m.endswith('_PASS') for m in markers): status = 'PASS_REPORTED'
    elif clips or summary: status = 'PARTIAL'
    result = dict(file=str(path),task=task,status=status,exit_code=exit_code,duration_s=duration,counts=dict(counts),markers=list(markers),clips=list(clips),media_summary=summary,min_available_mib=round(mem_min/1024,1) if mem_min is not None else None,oom_counter_max=oom,integration=integration,error_excerpts=list(errors))
    return {k:v for k,v in result.items() if v is not None and v != [] and v != {}}

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('logs',nargs='+',type=Path); p.add_argument('--max-chars',type=int,default=2000,help='Maximum JSON characters per log (minimum 500)'); p.add_argument('--pretty',action='store_true')
    args=p.parse_args()
    if args.max_chars<500: p.error('--max-chars must be >=500')
    failed=False
    for path in args.logs:
        try: r=analyze(path)
        except OSError as e:
            r={'file':str(path),'status':'READ_ERROR','error':str(e)[:200]}; failed=True
        def render(): return json.dumps(r,ensure_ascii=True,indent=2 if args.pretty else None,separators=None if args.pretty else (',',':'))
        if len(render())>args.max_chars:
            r['output_truncated']=True
            for key in ('error_excerpts','markers','clips','file','counts'):
                if len(render())<=args.max_chars: break
                if key=='file': r[key]=path.name[:100]
                else: r.pop(key,None)
            if len(render())>args.max_chars:
                r={k:r[k] for k in ('status','exit_code','media_summary','output_truncated') if k in r}; r['file']=path.name[:100]
        print(render())
    return int(failed)

if __name__=='__main__': raise SystemExit(main())
