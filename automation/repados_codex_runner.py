#!/usr/bin/env python3
"""Run one bounded Codex task, preserving JSONL evidence and reporting usage."""
import argparse, json, pathlib, subprocess, sys, time, datetime

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('task', help='Path to a concise task prompt')
    p.add_argument('--profile', choices=['eco','balanced','engineer','research'], default='eco')
    p.add_argument('--root', default='~/Documents/RePadOS')
    p.add_argument('--read-only', action='store_true')
    a=p.parse_args()
    root=pathlib.Path(a.root).expanduser().resolve()
    prompt=pathlib.Path(a.task).expanduser().read_text()
    if not prompt.strip(): p.error('Empty task')
    if len(prompt)>16000: p.error('Task exceeds 16000 characters; use targeted references')
    out=root/'logs'/'codex-usage'; out.mkdir(parents=True,exist_ok=True)
    stamp=datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
    log=out/(stamp+'.jsonl'); err=out/(stamp+'.stderr'); final=out/(stamp+'.md')
    effort={'eco':'low','balanced':'medium','engineer':'high','research':'high'}[a.profile]
    cmd=['codex','exec','-p','repados-'+a.profile,'--effort',effort,'--verbosity','low','--reasoning-summary','none','--no-subagents','--no-read-memories','--web-search','disabled','--json','--sandbox','read-only' if a.read_only else 'workspace-write','-C',str(root),'-o',str(final),'-']
    start=time.monotonic(); usage={}; turns=0; malformed=0; failed=False
    with log.open('x') as f, err.open('x') as e:
        proc=subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=e,text=True,encoding='utf-8',errors='replace')
        try:
            proc.stdin.write(prompt); proc.stdin.close()
            for line in proc.stdout:
                f.write(line); f.flush()
                try: event=json.loads(line)
                except ValueError: malformed+=1; continue
                if not isinstance(event,dict): continue
                if event.get('type')=='turn.completed':
                    turns+=1
                    for k,v in (event.get('usage') or {}).items():
                        if isinstance(v,int) and not isinstance(v,bool): usage[k]=usage.get(k,0)+v
                if event.get('type')=='turn.failed': failed=True
            rc=proc.wait()
        except KeyboardInterrupt:
            proc.terminate()
            try: proc.wait(timeout=10)
            except subprocess.TimeoutExpired: proc.kill(); proc.wait()
            rc=130
    result={'exit_code':rc,'status':'completed' if rc==0 and turns and not failed else 'incomplete_or_failed','profile':a.profile,'seconds':round(time.monotonic()-start,1),'completed_turns':turns,'reported_usage':usage or None,'unparsed_lines':malformed,'events':str(log),'stderr':str(err),'final_message':str(final) if final.exists() else None}
    if 'input_tokens' in usage and 'cached_input_tokens' in usage: result['uncached_input_tokens']=max(0,usage['input_tokens']-usage['cached_input_tokens'])
    (out/(stamp+'.summary.json')).write_text(json.dumps(result,indent=2)+'\n')
    print(json.dumps(result,indent=2)); return rc or (0 if result['status']=='completed' else 1)
if __name__=='__main__': sys.exit(main())
