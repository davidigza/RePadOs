"""Reproducible, offline memory integration suite for a diskless guest."""
import gzip
import json
import re
import subprocess as sp
import sys
from pathlib import Path
from phase39d_memory_audit import base, verify, check

OUT = base.ROOT / 'build/phase39d-4e5d5'
ENV = dict(base.ENV, CARGO_TARGET_DIR=str(OUT/'cargo'), ZIG_GLOBAL_CACHE_DIR=str(OUT/'zig'))
EXAMPLES = ['resource_validation', 'graphics_resource_supervisor', 'graphics_inspected_producer',
            'graphics_stall_before_sandbox', 'graphics_stall_after_authorization',
            'graphics_exit_prematurely', 'graphics_stall_after_transfer']


def execute(cmd, timeout=180, **kwargs):
    print('COMMAND', *cmd, flush=True)
    return sp.run(cmd, check=True, timeout=timeout, env=ENV, **kwargs)


def prepare():
    files = {}
    for name, source in [('init','init_resources'),('bin/sleep','child_guard_sleep')]:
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
        output=execute(cmd,timeout=100,stdin=sp.DEVNULL,stdout=sp.PIPE,stderr=sp.STDOUT).stdout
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
    check([n for n,_ in rounds] == list('01234567'), 'incomplete graphics stress rounds')
    for _,output in rounds:
        check_graphics(output)
    print('GRAPHICS_STRESS_OK rounds=8 sessions=112')
    for label, state in [('HEALTHY','Stopped'), ('DUPLICATE','Failed')]:
        controls = re.findall(r'^'+label+r'_ROUND_BEGIN (\d+)\n(.*?)^'+label+
                              r'_ROUND_END \1 fds=\d+ threads=1 rss=(\d+) kB$',text,re.S|re.M)
        check([n for n,_,_ in controls] == list('0123'), 'incomplete '+label)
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
        print('CONTROL_OK',label,'sessions=56','rss_KiB',[int(rss) for _,_,rss in controls])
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
