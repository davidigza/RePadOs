"""Private, diskless ARM64 guest. No board images are ever passed to QEMU."""
import gzip
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import power_candidate as pc

ROOT = pc.ROOT
os.chdir(ROOT)
OUT = ROOT / 'build/phase39d-system-stress'
OUT.mkdir(exist_ok=True)
Q = Path('/nix/store/blc56zblk24grddhh8ii55zap1arcl8x-qemu-host-cpu-only-11.1.2/bin/qemu-system-aarch64')
K = Path('/nix/store/qyrv87v9723l3vxirm4ibzp9x274zicd-linux-6.18.71/Image')
ALPHA = ROOT / 'build/repados-v020-alpha-r1'
TARGET = 'aarch64-unknown-linux-musl'
ENV = dict(os.environ, CARGO_TARGET_DIR=str(OUT/'cargo'), ZIG_GLOBAL_CACHE_DIR=str(OUT/'zig'),
           SOURCE_DATE_EPOCH='0', CARGO_NET_OFFLINE='true',
           RUSTFLAGS=f"--remap-path-prefix={ROOT}=/repados --remap-path-prefix={Path.home()}/.cargo=/cargo")
PINS = {
    Q:'9c35ed8aa2652bd677ef25d2bcde1d33700a1a37270119315cf4e8cb310421e8',
    K:'38361de13b6a1226f0967749db604ffbe6f31fef46744732c48a126c103e1743',
    pc.OUT.parent/'repados-integrated-v015-r2'/pc.BLOB:'45818db81117c8382fa96f2f859af4516135da2dd658c4c17b14b7be98932e34',
    pc.OUT.parent/'repados-integrated-v015'/pc.BLOB:'890ea31cad2ab89c58744b6c764e7a785ca39ac7801375df44156cfdb951ac8c',
    pc.OUT/pc.BLOB:'cc8ae100a655756b5d80181d107918e515f81f84d4d672236c82d6568a100f30',
    pc.TOUCH/pc.BLOB:pc.TOUCH_HASH, pc.BASE/pc.BLOB:pc.BASE_HASH,
    ALPHA/'manifest.json':'a0cf34be0f4a0457dc335eef1facff30b84e8024fc2d459a3c384d32f6bfe6b7',
    ALPHA/pc.BLOB:'245ae61f7afa828f1672fa6edecb40a4e4486042936692cc59dd679af1ba1a84',
    ROOT/'apps/repados-system/target'/TARGET/'release/repados-system':'e0c2fa61b8dbf018e98ffddfc8ce5585b480e063c8cea1e9ec00242e43afdf70',
}
def verify():
    for path, digest in PINS.items():
        pc.checked(path,digest)
        print('PIN_OK',path,digest)
    for pin in Path('build/apps').glob('*.sha256'):
        pc.checked(pin.with_suffix(''),pin.read_text().split()[0])
    for name,digest in json.loads((ALPHA/'manifest.json').read_bytes())['overlay'].items():
        if name.startswith('usr/bin/') and not name.endswith('supervisor'):
            for tree in ['alpha-target','alpha-repeat']:
                pc.checked(ROOT/'build'/tree/TARGET/'release'/Path(name).name,digest)
    print('PRESERVATION_OK',flush=True)

def build(files):
    manifests=['system/repados-'+x for x in ('protocol','surface','compositor','app-manager','power')]
    manifests+=['shell','apps/repados-system']
    release=OUT/'cargo'/TARGET/'release'
    tests=[]
    for directory in manifests:
        cmd=['cargo','zigbuild','--release','--frozen','--target',TARGET,
             '--manifest-path',directory+'/Cargo.toml']
        if directory=='shell':
            cmd+=['--features','repados-ui/alpha']
        print('BUILD',' '.join(cmd),flush=True)
        if directory in ['shell','apps/repados-system','system/repados-power','system/repados-app-manager']:
            sp.run(cmd,env=ENV,check=True)
        result=sp.run(cmd+['--tests','--message-format=json-render-diagnostics'],
                      env=ENV,stdout=sp.PIPE,check=True)
        for line in result.stdout.splitlines():
            item=json.loads(line)
            if item.get('executable') and item['profile']['test']:
                path=Path(item['executable'])
                code=path.read_bytes()
                pc.arm64(code)
                name='test/'+path.name
                print('LINUX_TEST',name,pc.sha(code))
                files[name]=code
                tests.append(f'{ROOT}/{directory} /{name}\n')
        files[str(ROOT/directory)[1:]]=None
    pc.check(len(tests)>=10,'missing test executables')
    files['suite']=''.join(tests).encode()
    for name in ['repados-ui','repados-app-manager','repados-system','repados-power']:
        path=release/name
        data=path.read_bytes()
        pc.arm64(data)
        print('LINUX_ELF',name,len(data),pc.sha(data))
        files['usr/bin/'+name]=data
        if name=='repados-system':
            files[str(path)[1:]]=data
    for cmd in ['bin/sleep','usr/bin/true','usr/bin/false']:
        files[cmd]=files['init']
    for path in Path('tests/fixtures/phase33').rglob('*'):
        if path.is_file():
            files[str(ROOT/path)[1:]]=path.read_bytes()
            files['fixtures/'+str(path.relative_to('tests/fixtures/phase33'))]=path.read_bytes()

def prepare(mode):
    init=OUT/'init'
    sp.run(['zig','cc','-target','aarch64-linux-musl','-static','-Os','-Wall','-Werror',
            'scripts/phase39d/init_system_stress.c','-o',init],env=ENV,check=True)
    files={'init':init.read_bytes()}
    for d in ['proc','sys','dev','tmp','bin','usr/bin']:
        files[d]=None

    binary = ROOT / (
        'build/phase39d-system-sandbox/cargo/'
        'aarch64-unknown-linux-musl/release/repados-system'
    )

    digest = (
        'dc8c877cff55edca1a1b5d76515247d660'
        'cc3e7344ce4f93f9893cc9b744dfd1'
    )

    pc.checked(binary, digest)

    data = binary.read_bytes()

    pc.arm64(data)

    pc.check(
        pc.sha(data) == digest,
        'System digest mismatch'
    )

    files['usr/bin/repados-system'] = data

    print(
        'SANDBOXED_SYSTEM_SHA256',
        pc.sha(data),
        flush=True
    )
    dirs=set()
    for path in files:
        dirs.update(str(p) for p in Path(path).parents if str(p)!='.')
    dirs.update(k for k,v in files.items() if v is None)
    chunks=[pc.entry(d,b'',0o040755) for d in sorted(dirs)]
    for name,data in sorted(files.items()):
        if data is not None:
            chunks.append(pc.entry(name,data,0o100755))
    raw=b''.join(chunks)+pc.entry('TRAILER!!!')
    pc.unpack(raw)
    image=gzip.compress(raw,compresslevel=2,mtime=0)
    (OUT/(mode+'.gz')).write_bytes(image)
    print('INITRAMFS',mode,len(image),pc.sha(image),flush=True)

def boot(mode):
    image=OUT/(mode+'.gz')
    print('HVF_ONLY virt-11.0 2048 MiB 3 vCPU',mode,pc.sha(image.read_bytes()),flush=True)
    cmd=[Q,'-nodefaults','-no-user-config','-no-reboot','-display','none','-monitor','none',
         '-serial','stdio','-nic','none','-machine','virt-11.0','-accel','hvf','-cpu','host',
         '-smp','3','-m','2048','-kernel',K,'-initrd',image,'-append',
         'console=ttyAMA0 rdinit=/init panic=1 loglevel=4 random.trust_cpu=on']
    result=sp.run(cmd,stdin=sp.DEVNULL,stdout=sp.PIPE,stderr=sp.STDOUT,timeout=240)
    print(result.stdout.decode(errors='replace'),flush=True)
    result.check_returncode()
    for key in [b'CAPABILITIES_OK',b'PHASE39B_PASS',b'SG_RENDERER_READY',b'SG_THREE_FRAMES_OK',b'SG_TOUCH_TOGGLE_OK',b'SG_SUPERVISOR_UNAFFECTED',b'SG_CLEANUP_OK',b'PHASE39D1D3_GRAPHICS_PASS',b'SG_SECURITY_STATUS_OK',b'SG_SECURITY_LIMITS_OK',b'SG_SECURITY_DESCRIPTORS_OK',b'SG_SECURITY_NAMESPACE_OK',b'PHASE39D1D4_SECURITY_PASS',b'PHASE39D1D5A_STRESS_PASS']+([b'SUITE_OK'] if mode=='suite' else []):
        pc.check(key in result.stdout.splitlines() or key==b'CAPABILITIES_OK' and key in result.stdout,'missing '+repr(key))

if __name__=='__main__':
    action,mode=sys.argv[1:]
    pc.check(mode in ['probe','suite'],'mode')
    verify()
    try:
        {'prepare':prepare,'boot':boot}[action](mode)
    finally:
        verify()
