"""Fresh Debian guest provisioning. Only virtual disks created in the lab."""
import argparse
import hashlib
import gzip
import os
from pathlib import Path
import subprocess as sp
import sys

ROOT = Path(__file__).resolve().parents[1]
LAB = ROOT / 'logs/rmc2a-vm'
PREFIX = Path('/nix/store/blc56zblk24grddhh8ii55zap1arcl8x-qemu-host-cpu-only-11.1.2')
QEMU = PREFIX / 'bin/qemu-system-aarch64'
IMG = PREFIX / 'bin/qemu-img'
BIOS = PREFIX / 'share/qemu/edk2-aarch64-code.fd'
ISO = LAB / 'debian-13.8.0-arm64-netinst.iso'


def validate():
    for path, digest in [
        (QEMU, '9c35ed8aa2652bd677ef25d2bcde1d33700a1a37270119315cf4e8cb310421e8'),
        (IMG, 'cd8988aecc4bd00b541f27ba80b6fb4ec46a720766d8573eb119b2c87604bf48'),
        (BIOS, '47765fe344818cbc464b1c14ae658fb4b854f5c2ceffa982411731eb4865594d'),
    ]:
        if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
            sys.exit(f'Unexpected file digest: {path}')
    sp.run(['node', ROOT / 'vm/verify-debian.cjs'], check=True)


def install(directory):
    directory.mkdir(mode=0o700)
    disk = directory / 'base.qcow2'
    sp.run([IMG, 'create', '-f', 'qcow2', disk, '20G'], check=True)
    (directory / 'preseed.cfg').write_bytes((ROOT / 'vm/preseed.cfg').read_bytes())
    (directory / 'rmc-getty.conf').write_bytes((ROOT / 'vm/rmc-getty.conf').read_bytes())
    for name in ('vmlinuz', 'initrd.gz'):
        with (directory / name).open('xb') as f:
            sp.run(['tar', '-xOf', ISO, 'install.a64/' + name], stdout=f, check=True)
    with (directory / 'initrd.gz').open('ab') as f:
        extra = sp.run(['cpio', '-o', '-H', 'newc'], cwd=directory, input=b'preseed.cfg\nrmc-getty.conf\n',
               stdout=sp.PIPE, check=True)
        f.write(gzip.compress(extra.stdout,mtime=0))
    return ['-kernel', 'vmlinuz', '-initrd', 'initrd.gz', '-append',
            'console=ttyAMA0,115200 auto=true priority=critical DEBIAN_FRONTEND=text fb=false quiet',
            '-device', 'virtio-scsi-pci', '-drive', f'if=none,id=cd,file={ISO},media=cdrom,format=raw,readonly=on',
            '-device', 'scsi-cd,drive=cd', '-nic', 'none', '-serial', 'stdio']


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('action', choices=['install','boot'])
    parser.add_argument('name', type=str)
    parser.add_argument('--cpu', choices=['hvf', 'tcg'], default='tcg')
    parser.add_argument('--base')
    parser.add_argument('--provision', action='store_true')
    parser.add_argument('--cinema', action='store_true', help='Offline UI lab with virtual input')
    parser.add_argument('--eme', action='store_true', help='Public video-only Widevine test')
    parser.add_argument('--kernel', action='store_true', help='Offline kernel build without a media drive')
    parser.add_argument('--ramstage', action='store_true', help='Offline RAM lab assembly')
    parser.add_argument('--ramtest', action='store_true', help='Read-only boot medium, no network')
    args = parser.parse_args()
    if args.ramstage or args.ramtest:
        if (args.action != 'boot' or args.eme or args.provision or args.cinema or args.kernel
                or (args.ramstage and args.ramtest)):
            parser.error('RAM lab needs a dedicated offline overlay')
    if args.kernel and (args.action != 'boot' or args.provision or args.cinema or args.eme):
        parser.error('kernel build must use an offline overlay')
    if args.eme and (not args.provision or args.action != 'boot'):
        parser.error('EME test requires a fresh connected overlay')
    if args.cinema and (args.provision or args.action != 'boot'):
        parser.error('Cinema requires an offline overlay')
    if not args.name.isalnum():
        parser.error('Choose an alphanumeric run name')
    os.umask(0o077)
    validate()
    directory = LAB / args.name
    if args.action == 'install':
        if args.provision or args.base:
            parser.error('Installer must be offline and fresh')
        extra = install(directory)
    else:
        if not args.base or not args.base.isalnum():
            parser.error('Specify --base RUN')
        base = LAB / args.base / 'base.qcow2'
        if base.resolve() != base or not base.is_file() or not (base.parent / 'offline').is_file():
            parser.error('Source disk must be from a completed lab run')
        directory.mkdir(mode=0o700)
        sp.run([IMG, 'create', '-f', 'qcow2', '-F', 'qcow2', '-b', base, directory / 'base.qcow2'], check=True)
        payload = ROOT / 'build/rmc2a-payload-v3.iso'
        if args.eme:
            payload = ROOT / 'build/alpha1-eme.iso'
            if not payload.is_file() or payload.is_symlink():
                parser.error('Missing test ISO')
        if args.cinema or args.ramstage:
            payload = ROOT / 'build/alpha1-cinema.iso'
            if not payload.is_file() or payload.is_symlink():
                parser.error('Missing test ISO')
        extra = ['-nic', 'user,model=virtio-net-pci' if args.provision else 'none',
                 '-device', 'virtio-scsi-pci', '-drive',
                 f'if=none,id=cd,file={payload},media=cdrom,format=raw,readonly=on',
                 '-device', 'scsi-cd,drive=cd', '-serial', 'stdio',
                 '-device', 'virtio-gpu-pci', '-audiodev', 'none,id=silent',
                 '-device', 'intel-hda', '-device', 'hda-output,audiodev=silent']
        if args.cinema:
            extra.extend(['-device', 'virtio-keyboard-pci', '-device', 'virtio-tablet-pci',
                          '-device', 'virtio-multitouch-pci',
                          '-qmp', 'unix:lab.sock,server=on,wait=off'])
        if args.ramtest:
            extra = ['-nic', 'none', '-serial', 'stdio', '-device', 'virtio-gpu-pci',
                     '-device','virtio-keyboard-pci','-device','virtio-multitouch-pci',
                     '-audiodev', 'none,id=silent', '-device', 'intel-hda',
                     '-device', 'hda-output,audiodev=silent']
        if args.kernel:
            extra = ['-nic', 'none', '-serial', 'stdio']
        os.mkfifo(directory / 'input', 0o600)
    cmd = [QEMU, '-machine', 'virt-11.0,accel=' + args.cpu, '-cpu',
           'host' if args.cpu == 'hvf' else 'cortex-a53', '-smp', '3', '-m', '2048',
           '-bios', BIOS, '-nodefaults', '-display', 'none', '-monitor', 'none', '-no-reboot',
           '-drive', 'if=virtio,file=base.qcow2,format=qcow2' + (',readonly=on' if args.ramtest else ''), '-device', 'virtio-rng-pci', *extra]
    print('Starting', directory, args.cpu, flush=True)
    if args.action == 'install':
        sp.run(cmd, check=True, cwd=directory, timeout=1200)
    else:
        with os.fdopen(os.open(directory / 'input', os.O_RDWR), 'rb') as feed, (directory / 'serial.log').open('xb') as serial:
            sp.run(cmd, check=True, cwd=directory, stdin=feed, stdout=serial)
    (directory / 'offline').touch(exist_ok=False)


if __name__ == '__main__':
    main()
