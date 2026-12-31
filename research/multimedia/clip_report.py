"""Measure one finished clip. Do not infer completion of its parent run."""
import argparse
import hashlib
import json
from pathlib import Path
from bench import valid_record


def require(condition, reason):
    if not condition:
        raise ValueError(reason)



def validate_guest_samples(samples):
    import math

    counters = (
        "cpuTicks", "idleTicks",
        "memorySomeUs", "oomKills"
    )

    memory = (
        "SwapTotalKiB", "MemTotalKiB",
        "MemAvailableKiB"
    )

    for sample in samples:
        t = sample.get("t")

        require(
            type(t) in (int, float)
            and math.isfinite(t)
            and t >= 0,
            "invalid guest timestamp"
        )

        for key in counters + memory:
            value = sample.get(key)
            require(
                type(value) is int and value >= 0,
                "invalid guest field: " + key
            )

        require(
            sample["MemAvailableKiB"]
            <= sample["MemTotalKiB"],
            "invalid available memory"
        )

        require(
            sample["idleTicks"] <= sample["cpuTicks"],
            "invalid idle counter"
        )

    for previous, current in zip(samples, samples[1:]):
        for key in counters:
            require(
                current[key] >= previous[key],
                "guest counter rollback: " + key
            )

        require(
            current["idleTicks"] - previous["idleTicks"]
            <= current["cpuTicks"] - previous["cpuTicks"],
            "invalid CPU interval"
        )


def measure(path, model, height):
    raw = path.read_bytes()
    lines = raw.decode().splitlines()
    features = [set(line.split(':', 1)[1].split()) for line in lines if line.startswith("Features")]
    require(features and all(('atomics' in f, 'asimddp' in f) == (model == 'hvf',)*2
                             for f in features), "CPU flags disagree")
    messages = [json.loads(line) for line in lines if line.startswith('{"') and '"event":' in line]
    require(sum(m['event']=='launch' for m in messages)==1, "expected one browser")
    launch = messages[0]
    require(launch['event']=='launch' and launch['seconds']==600 and
            launch['chrome']=='159.0.8154.112', "wrong browser or duration")
    events = [m for m in messages[1:] if m['event']!='guest']
    require([m['event'] for m in events[:3]]==['ready','eme','clip'] and
            all(valid_record(m) for m in events[:3]), "missing clip or invalid record")
    clip=events[2]
    for key in ("total", "decoded", "dropped"):
        require(
            type(clip[key]) is int,
            "invalid frame counter type: " + key
        )

    require(clip['height']==clip['actual']==height and 599.9<=clip['mediaTime']<=600.1,
            "wrong resolution or duration")
    require(clip['audioRunning'] is True and clip['peak']>0.001 and clip['audioBytes']>0,
            "missing decoded audio")
    require(clip['total']>clip['dropped']>=0 and clip['decoded']>0 and clip['elapsedMs']>=599000,
            "invalid video counters")
    completed=raw.rstrip().endswith(b'EXIT=0 PASS')
    if height==720:
        require(completed and [m['event'] for m in events[3:]]==['done','summary']
                and events[-1]['clearSignal'] is True, "missing 720p completion")
    samples=[m for m in messages[1:messages.index(clip)] if m['event']=='guest']
    validate_guest_samples(samples)
    require(len(samples)>=2 and samples[0]['t']<2 and samples[-1]['t']>=590 and
            all(0<b['t']-a['t']<20 for a,b in zip(samples,samples[1:])), "incomplete telemetry")
    first,last=samples[0],samples[-1]
    require(all(s['SwapTotalKiB']==0 and 1900000<s['MemTotalKiB']<=2097152
                for s in samples), "wrong RAM or swap")
    ticks=last['cpuTicks']-first['cpuTicks']
    idle=last['idleTicks']-first['idleTicks']
    require(0<=idle<=ticks and ticks>0, "invalid CPU sample")
    return dict(model=model, height=height, source=path.name, sourceSha256=hashlib.sha256(raw).hexdigest(),
                wholeRunPassed=completed, mediaSeconds=clip['mediaTime'], wallSeconds=clip['elapsedMs']/1000,
                presented=clip['total']-clip['dropped'], dropped=clip['dropped'],
                droppedPct=round(100*clip['dropped']/clip['total'],2),
                audioPeak=clip['peak'], sampledSeconds=last['t'], cpuBusyPct=round(100*(1-idle/ticks),2),
                minAvailableMiB=round(min(s['MemAvailableKiB'] for s in samples)/1024,1),
                memoryPressureUs=last['memorySomeUs']-first['memorySomeUs'],
                oomKills=last['oomKills']-first['oomKills'])


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument('model',choices=['hvf','tcg'])
    cli.add_argument('height',type=int,choices=[480,720])
    cli.add_argument('path',type=Path)
    args=cli.parse_args()
    result=measure(args.path,args.model,args.height)
    print(json.dumps(result,sort_keys=True))
    require(result['oomKills']==0, "out of memory")
