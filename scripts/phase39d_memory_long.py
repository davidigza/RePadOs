"""Reproducible, offline memory integration suite for a diskless guest."""
import gzip
import json
import re
import subprocess as sp
import sys
from pathlib import Path
from phase39d_memory_audit import base, verify, check

OUT = base.ROOT / 'build/phase39d-4e5d6-2b'
ENV = dict(base.ENV, CARGO_TARGET_DIR=str(OUT/'cargo'), ZIG_GLOBAL_CACHE_DIR=str(OUT/'zig'))
EXAMPLES = ['resource_validation', 'graphics_resource_supervisor', 'graphics_inspected_producer',
            'graphics_stall_before_sandbox', 'graphics_stall_after_authorization',
            'graphics_exit_prematurely', 'graphics_stall_after_transfer']


def execute(cmd, timeout=180, **kwargs):
    print('COMMAND', *cmd, flush=True)
    return sp.run(cmd, check=True, timeout=timeout, env=ENV, **kwargs)


def prepare():
    files = {}
    for name, source in [('init','init_resources_long'),('bin/sleep','child_guard_sleep')]:
        target = OUT / source
        execute(['zig','cc','-target','aarch64-linux-musl','-Wall','-Werror','-static','-Os',
                 f'scripts/phase39d/{source}.c','-o',target])
        files[name] = target.read_bytes()
    for crate in ['app-manager','memory','surface-linux','budgeted-surface','sandbox']:
        cmd = ['cargo','zigbuild','--release','--frozen','--target',base.TARGET,
               '--manifest-path',f'system/repados-{crate}/Cargo.toml']
        if crate == 'app-manager':
            cmd += ['--features','guest-diagnostics']
        result = execute(cmd+['--tests','--message-format=json-render-diagnostics'], stdout=sp.PIPE)
        tests = [Path(item['executable']) for item in map(json.loads,result.stdout.splitlines())
                 if item.get('executable') and item['profile']['test']
                 and (crate != 'app-manager' or item['target']['kind']==['lib'])]
        check(len(tests)==1, f'unexpected test inventory {tests}')
        files[crate] = tests[0].read_bytes()
    execute(cmd+['--features','guest-diagnostics']+[v for name in EXAMPLES for v in ['--example',name]])
    for example in EXAMPLES:
        files[example.replace('_','-')] = (OUT/'cargo'/base.TARGET/'release/examples'/example).read_bytes()
    archive = bytearray()
    for directory in ['proc','sys','tmp','dev','bin']:
        archive.extend(base.pc.entry(directory,b'',0o040755))
    for name, data in sorted(files.items()):
        base.pc.arm64(data)
        print('ELF',name,len(data),base.pc.sha(data))
        archive.extend(base.pc.entry(name,data,0o100755))
    archive.extend(base.pc.entry('TRAILER!!!'))
    base.pc.unpack(archive)
    image = OUT/'guest.cpio.gz'
    image.write_bytes(gzip.compress(bytes(archive),compresslevel=2,mtime=0))
    print("GUEST_IMAGE",image,base.pc.sha(image.read_bytes()))
    return image


def check_graphics(text):
    for marker in ('FRAME_DURING_STALL_OK', 'FRAME_DURING_QUARANTINE_OK',
                   'QUARANTINE_RECOVERED', 'BUDGET_SUPERVISOR_PASS', 'RECOVERY_NO_DESCRIPTOR_LEAKS',
                   'RECOVERY_NO_CHILDREN_LEFT', 'RECOVERY_SUPERVISOR_PASS'):
        check(text.splitlines().count(marker) == 1, 'missing or duplicated '+marker)
    for marker in ('RESOURCE_GROUP_CLEAN', 'BUDGET_SESSION_RELEASE_OK'):
        cycles = re.findall(r'^'+marker+r' cycle=(\d+) ', text, re.M)
        check(cycles == list(map(str, range(14))), 'incomplete '+marker)
    check('RECOVERY_FAULT_OK cycle=12 case=DUPLICATE_PACKET stage=END_OF_STREAM ' in text,
          'second packet was not rejected')
    for marker in ('COMPOSITOR_FRAME_OK', 'BUDGET_FRAME_VALIDATION_OK', 'RECOVERY_SUCCESS'):
        check(re.findall(r'^'+marker+r' cycle=(\d+)$', text, re.M) ==
              list(map(str, range(1,14,2))), 'unexpected successful frames')
    states = re.findall(r'^MANAGED_GRAPHICS_STATE cycle=(\d+) state=(\w+)$',text,re.M)
    check(states == [(str(n), 'Stopped' if n % 2 else 'Failed') for n in range(14)],
          'unexpected application lifecycle')
    check('PRODUCTION_LAUNCH_REMAINS_DISABLED' in text.splitlines(), 'missing gate check')


def boot(image, ram):
    check(ram in (1024,2048),'guest memory profile')
    cmd=[base.Q,'-nodefaults','-no-user-config','-no-reboot','-display','none','-monitor','none',
         '-serial','stdio','-nic','none','-machine','virt-11.0','-accel','hvf','-cpu','host',
         '-smp','3','-m',str(ram),'-kernel',base.K,'-initrd',image,'-append',
         'console=ttyAMA0 rdinit=/init panic=1 loglevel=4']
    try:
        output=execute(cmd,timeout=900,stdin=sp.DEVNULL,stdout=sp.PIPE,stderr=sp.STDOUT).stdout
    except (sp.TimeoutExpired,sp.CalledProcessError) as error:
        print((error.stdout or b'').decode(errors='replace'))
        raise
    text=output.decode(errors='replace').replace('\r','')
    print(text,flush=True)
    for required in ['GUEST aarch64 6.18.71 CPUs=3','UNSUPPORTED_CONTROLLERS_REJECTED',
                     'PARTIAL_SPAWN_CLEANUP_OK','HEALTHY_MEMORY_VERIFIED','TREE_REAPED',
                     'RESOURCE_GUEST_CLEAN groups_removed children_reaped','reboot: Power down']:
        check(required in text,'missing '+required)
    rounds = re.findall(r'^GRAPHICS_ROUND_BEGIN (\d+)\n(.*?)^GRAPHICS_ROUND_END \1 fds=\d+ threads=1 rss=\d+ kB$',text,re.S|re.M)
    check([n for n,_ in rounds] == list(map(str, range(72))), 'incomplete graphics stress rounds')
    for _,output in rounds:
        check_graphics(output)
    print('GRAPHICS_STRESS_OK rounds=72 sessions=1008')
    for label, state in [('HEALTHY','Stopped'), ('DUPLICATE','Failed')]:
        controls = re.findall(r'^'+label+r'_ROUND_BEGIN (\d+)\n(.*?)^'+label+
                              r'_ROUND_END \1 fds=\d+ threads=1 rss=(\d+) kB$',text,re.S|re.M)
        check([n for n,_,_ in controls] == list(map(str, range(72))), 'incomplete '+label)
        for _,output,_ in controls:
            lines = output.splitlines()
            for marker in ('BUDGET_FINAL_EMPTY','RECOVERY_NO_DESCRIPTOR_LEAKS',
                           'RECOVERY_NO_CHILDREN_LEFT','RECOVERY_SUPERVISOR_PASS'):
                check(lines.count(marker)==1, 'missing '+marker)
            for cycle in range(14):
                check(f'MANAGED_GRAPHICS_STATE cycle={cycle} state={state}' in lines,
                      'bad control state')
                marker = (f'COMPOSITOR_FRAME_OK cycle={cycle}' if label == 'HEALTHY' else
                          f'RECOVERY_FAULT_OK cycle={cycle} case=DUPLICATE_PACKET stage=END_OF_STREAM ')
                check(marker in lines if label == 'HEALTHY' else marker in output,'bad control outcome')
        print('CONTROL_OK',label,'sessions=1008','rss_KiB',[int(rss) for _,_,rss in controls])
    summaries=re.findall(r'test result: ok\. (\d+) passed; 0 failed; 0 ignored; 0 measured; 0 filtered out',text)
    check(len(summaries)==4,'incomplete guest tests')
    for test in ('retained_owner_and_retry', 'failed_spawn_and_crash_allow_restart'):
        check('test process::guest::tests::'+test+' ... ok' in text.splitlines(), 'missing '+test)
    manager = re.findall(r'test result: ok\. (\d+) passed; 0 failed; 0 ignored; 0 measured; [1-9]\d* filtered out',text)
    check(manager == ['2'], 'incomplete manager tests')
    print('MANAGER_GUEST_TESTS', manager[0])
    summaries.extend(manager)
    print('ARM64_TESTS',sum(map(int,summaries)),summaries)
    exits=re.findall(r'PRESSURE_EXIT pid=(\d+) grouped=true high=None .*?timeout=false signal=Some\(9\)',text)
    check(len(set(exits))==2,'expected two distinct fault cycles')
    print('KERNEL_OOM_PIDS', re.findall(r'Killed process (\d+)',text),'REAPED',exits)


    for label, expected_successes in (
        ('GRAPHICS', 504),
        ('HEALTHY', 1008),
        ('DUPLICATE', 0),
    ):
        pattern = (
            r'^' + label + r'_ROUND_BEGIN (\d+)\n(.*?)^'
            + label + r'_ROUND_END \1 fds=(\d+) threads=1 rss=(\d+) kB$'
        )
        records = re.findall(pattern, text, re.S | re.M)
        check(len(records) == 72, 'incomplete extended workload ' + label)
        check([int(r[0]) for r in records] == list(range(72)),
              'unexpected round order')
        check(all(int(r[2]) == 4 for r in records), 'descriptor drift')

        successes = 0
        faults = 0
        for number, body, fds, rss in records:
            lines = body.splitlines()

            for marker in ('RESOURCE_GROUP_CLEAN', 'BUDGET_SESSION_RELEASE_OK'):
                cycles = re.findall(r'^' + marker + r' cycle=(\d+) ', body, re.M)
                check(cycles == list(map(str, range(14))), 'missing cleanup ' + marker)

            for marker in (
                'BUDGET_FINAL_EMPTY',
                'RECOVERY_NO_DESCRIPTOR_LEAKS',
                'RECOVERY_NO_CHILDREN_LEFT',
                'RECOVERY_SUPERVISOR_PASS',
                'PRODUCTION_LAUNCH_REMAINS_DISABLED',
            ):
                check(lines.count(marker) == 1, 'missing invariant ' + marker)

            success_cycles = re.findall(r'^RECOVERY_SUCCESS cycle=(\d+)$', body, re.M)
            fault_cycles = re.findall(r'^RECOVERY_FAULT_OK cycle=(\d+) ', body, re.M)

            check(sorted(map(int, success_cycles + fault_cycles)) == list(range(14)),
                  'incomplete session outcomes')

            successes += len(success_cycles)
            faults += len(fault_cycles)

            frames = re.findall(r'^COMPOSITOR_FRAME_OK cycle=(\d+)$', body, re.M)
            check(frames == success_cycles, 'frame outcome mismatch')

            adoptions = re.findall(r'^COMPOSITOR_ADOPTION_OK cycle=(\d+) ', body, re.M)
            check(adoptions == success_cycles, 'frame adoption mismatch')

        check(successes == expected_successes, 'unexpected success count')
        check(successes + faults == 1008, 'unexpected session count')

        samples = []
        for line in text.splitlines():
            if line.startswith('ALLOCATOR_SAMPLE mode=' + label + ' '):
                fields = dict(re.findall(r'(\w+)=(\w+)', line))
                samples.append(fields)

        check(len(samples) == 73, 'incomplete allocator samples')
        check([int(x['operations']) for x in samples] ==
              [14 * n for n in range(73)], 'invalid allocator sample order')

        for sample in samples:
            check(int(sample['allocated']) - int(sample['freed']) ==
                  int(sample['live']), 'allocator accounting mismatch')
            check(int(sample['allocs']) - int(sample['deallocs']) ==
                  int(sample['blocks']), 'allocator block mismatch')

        live = [int(x['live']) for x in samples[1:]]
        blocks = [int(x['blocks']) for x in samples[1:]]
        rss = [int(r[3]) for r in records]

        print('EXTENDED_RSS', label, rss)
        print('EXTENDED_RSS_DELTA', label, rss[-1] - rss[0])
        print('EXTENDED_ALLOCATOR_LIVE', label, live)
        print('EXTENDED_ALLOCATOR_BLOCKS', label, blocks)

        check(len(set(live)) == 1, 'live allocation drift ' + label)
        check(len(set(blocks)) == 1, 'live block drift ' + label)

        print('EXTENDED_WORKLOAD_PASS', label,
              'sessions=1008', 'successes='+str(successes),
              'faults='+str(faults), 'fds=4', 'threads=1')

    print('EXTENDED_PROFILE_PASS', ram, 'sessions=3024')


if __name__ == '__main__':
    verify()
    try:
        OUT.mkdir(exist_ok=True)
        for args in [['rustc','-V'],['zig','version'],['cargo-zigbuild','--version']]:
            execute(args)
        image=prepare()
        verify()
        for mb in sys.argv[1:] or ['2048']:
            boot(image,int(mb))
    finally:
        verify()
