#!/usr/bin/env python3
"""Turbo 0.3: read-only evidence inventory and restricted patch checks."""
import argparse, hashlib, json, pathlib, re, subprocess, sys
import repados_turbo as core
import repados_turbo_v02 as state

END = re.compile(r'^END .*? EXIT=(\d+) (PASS|FAIL)\s*$', re.M)
PATTERNS = ('*alpha1*720*.log','*alpha1*v3*.log','*alpha1*finish*.log','*alpha1*k-verify*.log','*alpha1*k-modules*.log','*alpha1*ramlink*.log','*alpha1*k-kbuild*.log')

def evidence(repo):
    paths=set()
    for pattern in PATTERNS:
        paths.update((repo.root/'logs').glob(pattern))
    records=[]
    for path in sorted(paths)[-60:]:
        name=str(path.relative_to(repo.root))
        try:
            p=repo.path(name)
            if p.stat().st_size>8*1024*1024: raise ValueError('oversize')
            raw=p.read_bytes(); text=raw.decode('utf-8','replace')
            ends=END.findall(text)
            result='INCOMPLETE' if not ends else ('PASS' if ends[-1]==('0','PASS') else 'FAIL')
            metrics=[]
            for line in text.splitlines():
                if not line.startswith('{'): continue
                try: obj=json.loads(line)
                except ValueError: continue
                if isinstance(obj,dict) and any(k in obj for k in ('decodedFrames','droppedFrames','totalVideoFrames','droppedVideoFrames','licensedPlayback')):
                    metrics.append({k:v for k,v in obj.items() if k in ('event','decodedFrames','droppedFrames','totalVideoFrames','droppedVideoFrames','licensedPlayback','elapsedMs','clearSignal','audioRunning')})
            records.append(dict(path=name,sha256=hashlib.sha256(raw).hexdigest(),result=result,media_samples=metrics[-2:]))
        except (OSError,ValueError) as e: records.append(dict(path=name,result='BLOCKED',reason=str(e)))
    return {'scope':'Individual log exit status only; not phase acceptance or hardware validation','records':records}

def validate(repo,name):
    p=repo.path(name)
    if p.suffix!='.patch' or p.stat().st_size>65536: raise ValueError('Expected patch <=64 KiB')
    raw=p.read_bytes(); text=raw.decode('utf-8')
    # Deliberately limited to ordinary modifications of existing automation test files.
    if re.search(r'^(?:new file|deleted file|old mode|new mode|rename |copy |GIT binary patch|Binary files)',text,re.M): raise ValueError('Unsupported patch operation')
    headers=re.findall(r'^(?:---|\+\+\+) (.+)$',text,re.M)
    diffs=re.findall(r'^diff --git (\S+) (\S+)$',text,re.M)
    if not diffs or len(headers)!=2*len(diffs): raise ValueError('Expected standard git unified diff')
    for i,(a,b) in enumerate(diffs):
        if not a.startswith('a/') or b!='b/'+a[2:] or headers[2*i:2*i+2]!=[a,b]: raise ValueError('Path mismatch')
        rel=a[2:]; parts=pathlib.PurePosixPath(rel).parts
        if '..' in parts or not re.fullmatch(r'automation/turbo/tests/test_[A-Za-z0-9_]+\.py',rel): raise ValueError('Only existing Turbo test files allowed in v0.3')
        if repo.path(rel)!=repo.root/rel: raise ValueError('Symlink path denied')
    r=subprocess.run(['git','-c','core.hooksPath=/dev/null','apply','--check','--',str(p)],cwd=repo.root,capture_output=True,text=True,timeout=15)
    return {'result':'PASS' if r.returncode==0 else 'FAIL','scope':'Patch applicability only; not correctness; no application','output':(r.stderr or r.stdout)[:2000]}

def main():
    p=argparse.ArgumentParser(); p.add_argument('--root',default=str(pathlib.Path.home()/'Documents/RePadOS')); p.add_argument('--profile',choices=['auto',*core.MODELS],default='auto'); p.add_argument('command',choices=['reconcile','validate','plan','state','next','status','ask','analyze','propose','init-state','review-state']); p.add_argument('task',nargs='?',default=''); a=p.parse_args(); repo=core.Repo(a.root)
    if a.command=='reconcile': print(json.dumps(evidence(repo),indent=2)); return 0
    if a.command=='validate':
        result=validate(repo,a.task); print(json.dumps(result,indent=2)); return int(result['result']!='PASS')
    if a.command=='plan':
        data=state.load(repo); task=next((t for t in data['tasks'] if t['status']=='pending'),None)
        if not task: raise ValueError('No pending task')
        return core.run(repo,'Plan only, no changes. Reviewed state: '+json.dumps({'phase':data['phase'],'task':task,'boundary':data['boundary']})+'. Do not infer completion. '+a.task,'code' if a.profile=='auto' else a.profile)
    sys.argv=[sys.argv[0],'--root',a.root,'--profile',a.profile,a.command]+([a.task] if a.task else [])
    return state.main()

if __name__=='__main__':
    try: raise SystemExit(main())
    except (OSError,ValueError,RuntimeError,KeyError,subprocess.SubprocessError) as e: raise SystemExit('BLOCKED: '+str(e))
