#!/usr/bin/env python3
"""Turbo 0.4: explicit bounded context, read-only proposals."""
import argparse, json, pathlib, sys, hashlib, time
import repados_turbo as core
import repados_turbo_v02 as state
import repados_turbo_v03 as v3

FILES=('research/multimedia/clip_report.py','research/multimedia/test_clip_report.py')

def evidence(repo):
    report=v3.evidence(repo)
    for r in report['records']:
        if r['result']=='BLOCKED': continue
        raw=repo.path(r['path']).read_bytes()
        if hashlib.sha256(raw).hexdigest()!=r['sha256']:
            r.update(result='BLOCKED',reason='Changed during read'); continue
        clips=[]
        for line in raw.splitlines():
            if not line.startswith(b'{'): continue
            try: x=json.loads(line)
            except ValueError: continue
            if not isinstance(x,dict) or x.get('event')!='clip': continue
            c={k:x[k] for k in ('height','actual','total','decoded','dropped','mediaTime','elapsedMs','audioRunning','audioBytes','peak','waits') if k in x}
            t,d=c.get('total'),c.get('dropped')
            if type(t)==int and type(d)==int and 0<=d<=t and t>0: c['droppedPct']=round(100*d/t,2)
            clips.append(c)
        r['clips']=clips
    return report

def context(repo, command, task):
    s=state.load(repo)
    pending=next((t for t in s['tasks'] if t['status']=='pending'),None)
    records=evidence(repo)['records']
    relevant=[{k:r[k] for k in ('path','result','clips') if k in r} for r in records if r.get('clips') or any(x in r['path'] for x in ('ramlink','v3-result','v3-off','k-verify2'))]
    data={'phase':s['phase'],'task':pending,'boundary':s['boundary'],'evidence':relevant,'request':task,'files':{}}
    if command=='propose':
        for name in FILES:
            raw=repo.path(name).read_bytes()
            if len(raw)>10000: raise ValueError('Source exceeds context budget: '+name)
            data['files'][name]=raw.decode('utf-8')
    return data

def main():
    p=argparse.ArgumentParser(description=__doc__); p.add_argument('--root',default=str(pathlib.Path.home()/'Documents/RePadOS')); p.add_argument('--profile',choices=['auto',*core.MODELS],default='auto'); p.add_argument('command',choices=['reconcile','context','plan','propose','state','next','status','ask','analyze','validate','init-state','review-state']); p.add_argument('task',nargs='?',default=''); a=p.parse_args(); repo=core.Repo(a.root)
    if a.command=='reconcile': print(json.dumps(evidence(repo),indent=2)); return 0
    if a.command in ('context','plan','propose'):
        data=context(repo,'propose' if a.command=='context' else a.command,a.task)
        if a.command=='context': print(json.dumps(data,indent=2)); return 0
        model,ctx=core.MODELS['code' if a.profile=='auto' else a.profile]
        payload=json.dumps(data,ensure_ascii=False,separators=(',',':'))
        if len(payload.encode())>ctx*2: raise ValueError('Context byte budget exceeded; use code profile or narrow inputs')
        start=time.monotonic()
        result=core.api('/api/chat',{'model':model,'messages':[{'role':'system','content':core.SYSTEM+' Use supplied evidence and exact source paths. No tools available. Log PASS is not phase acceptance. For proposals give regression tests first, then minimal suggested changes. State missing evidence explicitly.'},{'role':'user','content':payload}],'stream':False,'think':False,'keep_alive':0,'options':{'num_ctx':ctx,'num_predict':1024,'temperature':0}})
        print(json.dumps({'input_tokens':result.get('prompt_eval_count'),'output_tokens':result.get('eval_count'),'seconds':round(time.monotonic()-start,2),'done_reason':result.get('done_reason')}),file=sys.stderr)
        if result.get('done_reason')!='stop' or not result.get('message',{}).get('content'): raise ValueError('Incomplete model response')
        print(result['message']['content']); return 0
    sys.argv=[sys.argv[0],'--root',a.root,'--profile',a.profile,a.command]+([a.task] if a.task else [])
    return v3.main()

if __name__=='__main__':
    try: raise SystemExit(main())
    except (OSError,ValueError,RuntimeError,KeyError) as e: raise SystemExit('BLOCKED: '+str(e))
