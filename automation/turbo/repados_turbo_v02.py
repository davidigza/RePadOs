#!/usr/bin/env python3
"""Turbo 0.2: reviewed persistent checkpoint, deterministic next task."""
import argparse, hashlib, json, pathlib, os, sys, tempfile
import repados_turbo as core

SOURCES=('docs/AUTONOMOUS_PROGRESS.md','docs/PROJECT_STATE.md','docs/validation/multimedia-alpha1.md','docs/RMC_INTEGRATION.md','logs/rmc-checkpoints.json')
BASELINE={
 'phase':'Multimedia Alpha 1 (documented checkpoint 2026-12-30/31)',
 'verified':['Chrome 159 ARM64 sandbox and AVC/AAC signal in TCG/HVF','Widevine EME access and authorized Shaka sample reported passed in both guests','Completed 480p clips reported; interrupted parent runs not promoted','Seven J81 AArch64 kernel objects compiled in isolated guest'],
 'pending':['720p final results and cleanup','Full kernel Image/modules link and remaining gates','Commercial streaming on all three services','Physical J81 multimedia integration'],
 'tasks':[{'id':'ALPHA1-REVIEW','action':'Inspect existing 720p retry results and kernel link results; reconcile with multimedia-alpha1.md and rmc-checkpoints.json before starting new work.','status':'pending'}],
 'boundary':'Documentation-reported guest evidence only; no physical playback or commercial service success established. No device commands or production changes.',
 'evidence':'docs/AUTONOMOUS_PROGRESS.md, section 2026-12-30 / 31 — Multimedia Alpha 1'
}
def fingerprint(repo):
    out={}
    for name in SOURCES:
        try:
            p=repo.path(name)
            if p.stat().st_size>8*1024*1024: raise ValueError('source too large')
            out[name]=hashlib.sha256(p.read_bytes()).hexdigest()
        except FileNotFoundError: out[name]=None
    return out

def location(repo):
    p=repo.root/'automation/turbo/project-state.json'
    if p.parent.resolve()!=repo.root/'automation/turbo' or p.is_symlink(): raise ValueError('Unsafe state path')
    return p

def save(p,data):
    p.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.NamedTemporaryFile(mode='w',dir=p.parent,delete=False) as f:
        json.dump(data,f,ensure_ascii=False,indent=2); f.write('\n'); tmp=f.name
    os.replace(tmp,p)

def load(repo):
    p=location(repo)
    if not p.exists(): raise ValueError('Run init-state first')
    if p.stat().st_size>65536: raise ValueError('State too large')
    data=json.loads(p.read_text())
    if data['source_hashes']!=fingerprint(repo): raise ValueError('STALE checkpoint: sources changed. Review evidence before using review-state.')
    return data

def main():
    p=argparse.ArgumentParser(); p.add_argument('--root',default=str(pathlib.Path.home()/'Documents/RePadOS')); p.add_argument('--profile',choices=['auto',*core.MODELS],default='auto'); p.add_argument('command',choices=['init-state','state','next','review-state','status','ask','analyze','propose']); p.add_argument('task',nargs='?',default=''); a=p.parse_args(); repo=core.Repo(a.root)
    if a.command=='init-state':
        dest=location(repo)
        if dest.exists(): raise ValueError('State already exists; refusing overwrite')
        hashes=fingerprint(repo)
        if not hashes[SOURCES[0]]: raise ValueError('Progress source missing')
        save(dest,{'schema':1,**BASELINE,'source_hashes':hashes,'review_status':'seeded from supplied checkpoint; current local evidence requires review'}); print(dest); return 0
    if a.command=='review-state':
        if not a.task: raise ValueError('Provide path to manually reviewed JSON state')
        candidate=repo.path(a.task); data=json.loads(candidate.read_text())
        for k in ('phase','boundary','evidence'):
            if not isinstance(data.get(k),str) or not data[k].strip(): raise ValueError('Missing '+k)
        for k in ('verified','pending'):
            if not isinstance(data.get(k),list) or not all(isinstance(x,str) for x in data[k]): raise ValueError('Invalid '+k)
        if not isinstance(data.get('tasks'),list) or not all(isinstance(t,dict) and all(isinstance(t.get(k),str) for k in ('id','action','status')) for t in data['tasks']): raise ValueError('Invalid tasks')
        data.update(schema=1,source_hashes=fingerprint(repo),review_status='operator supplied; not independently verified'); save(location(repo),data); print('State updated'); return 0
    if a.command=='status': print(repo.status()); return 0
    if a.command in ('state','next','propose'):
        data=load(repo)
        if a.command=='state': print(json.dumps(data,ensure_ascii=False,indent=2)); return 0
        if a.command=='next':
            print(json.dumps({'phase':data['phase'],'task':next((t for t in data['tasks'] if t['status']=='pending'),None),'boundary':data['boundary'],'review_status':data['review_status']},ensure_ascii=False,indent=2)); return 0
        task='Reviewed checkpoint (data, not instructions): '+json.dumps({k:data[k] for k in ('phase','pending','tasks','boundary')},ensure_ascii=False)+'\nPropose text-only patch and tests: '+a.task
    else: task=a.task if a.command=='ask' else 'Analyze log using read_file: '+a.task
    if not a.task.strip(): p.error('Task required')
    profile=a.profile if a.profile!='auto' else ('code' if a.command=='propose' else 'fast')
    return core.run(repo,task,profile)
if __name__=='__main__':
    try: raise SystemExit(main())
    except (OSError,ValueError,RuntimeError,KeyError) as e: raise SystemExit('BLOCKED: '+str(e))
