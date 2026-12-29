"""Private offline Alpha assembly. No device discovery or transport."""
import gzip
import json
import os
from pathlib import Path
import subprocess
import sys
import zlib

if __package__:
    from . import power_candidate as pc
else:
    import power_candidate as pc

REFERENCE = pc.OUT.parent / "repados-integrated-v015-r2"
PIN = "45818db81117c8382fa96f2f859af4516135da2dd658c4c17b14b7be98932e34"
BUILD = pc.ROOT / "build"
TARGET = "aarch64-unknown-linux-musl"
SUP = "usr/bin/repados-supervisor"
BINS = ("repados-ui", "repados-power", "repados-app-manager", "repados-system")
HOOK = b"""#!/bin/sh
umask 077
mkdir -p /var/log || exit 1
if [ -f /lib/modules/apple_z2.ko ]; then insmod /lib/modules/apple_z2.ko >/var/log/apple-z2.log 2>&1; fi
exec /usr/bin/repados-supervisor
"""


def supervisor(source):
    pc.check(pc.sha(source) == "46620a4d21d532a7c77df447ff4e482b6afa538ab564d2374dc5d41743ccf094",
             "review supervisor source")
    text = source.decode()
    for old, new in [
        ("v0.1.1", "v0.2.0 Alpha"),
        ('[ "$WAIT" -lt 15 ]', '[ "$WAIT" -lt 60 ]'),
        ("USB recovery remains independent", "Network recovery disabled"),
        ("Leaving USB recovery available", "No further automatic launches"),
        ("log() {", '''log() {
    if [ -f "$LOGDIR/supervisor.log" ] &&
       [ "$(wc -c < "$LOGDIR/supervisor.log")" -ge 8192 ]; then
        mv -f "$LOGDIR/supervisor.log" "$LOGDIR/supervisor.previous" || exit 1
    fi'''),
        ("\n}\n\ntrap 'exit", '''
    for pid in "$UI_PID" "$POWER_PID"; do
        [ -n "$pid" ] || continue
        if kill -0 "$pid" 2>/dev/null; then
            sleep 1
            kill -KILL "$pid" 2>/dev/null || true
        fi
        wait "$pid" 2>/dev/null || true
    done
}

trap 'exit''')
    ]:
        pc.check(old in text, "missing supervisor anchor")
        text = text.replace(old, new)
    return text.encode()


def audit(parts, files):
    kernel = gzip.decompress(parts["Image.gz"])
    marker = kernel.index(b"IKCFG_ST")
    config = zlib.decompress(kernel[marker+8:], 31)
    options = set(config.decode().splitlines())
    pc.check("CONFIG_BLK_DEV_NVME=m" in options and "# CONFIG_NVME_APPLE is not set" in options
             and "CONFIG_APPLE_ASP=y" not in options, "unexpected built-in storage support")
    modules = sorted(n for n in files if ".ko" in n)
    expected = ["apple_z2", "brcmfmac", "brcmutil", "cfg80211", "repados-d2207-readonly", "rfkill"]
    pc.check(modules == ["lib/modules/" + n + ".ko" for n in expected], "module inventory")
    dt = REFERENCE / "t7001-j81.dtb"
    status = subprocess.check_output(["fdtget", "-t", "s", dt, "/soc/pcie@610000000", "status"],
                                     timeout=5).strip()
    pc.check(status == b"disabled" and dt.read_bytes() == parts[dt.name], "PCIe state")
    return dict(config_sha256=pc.sha(config), pcie=status.decode(), modules=modules,
                compiled=[k for k in ("SECCOMP_FILTER", "NAMESPACES", "USER_NS", "CGROUPS",
                                        "SECURITY_LANDLOCK", "MEMFD_CREATE")
                          if "CONFIG_" + k + "=y" in options])


def assemble(target):
    parts = {n: (REFERENCE / n).read_bytes() for n in pc.PARTS}
    pc.check(pc.sha(b"".join(parts.values())) == PIN, "reference split mismatch")
    raw = gzip.decompress(parts["initramfs.gz"])
    files = pc.unpack(raw)
    pc.check(b"root=" not in parts["bootargs"] and b"rdinit=/init" in parts["bootargs"], "root")
    pc.check(b"while true" in files["init"][1] and pc.HOOK.encode() in files["init"][1], "init")
    pc.check(files["init_functions.sh"][1].count(b"storage operation blocked") == 11, "storage guards")
    pc.check(files["usr/bin/charging-policy"][1].endswith(b"exit 1\n"), "charge policy")
    pc.check(pc.sha(files[pc.MODULE][1]) == pc.KO_HASH, "module pin")
    source = pc.ROOT / "system/repados-supervisor/repados-supervisor.sh"
    changes = {SUP: supervisor(source.read_bytes()), pc.HOOK: HOOK}
    for data in changes.values():
        subprocess.run(["/bin/sh", "-n"], input=data, check=True)
    for name in BINS:
        data = (target / TARGET / "release" / name).read_bytes()
        pc.arm64(data)
        changes["usr/bin/" + name] = data
    pc.check(b"0.2.0 Alpha" in changes["usr/bin/repados-ui"], "missing Alpha UI feature")
    overlay = {n: (0o100755, data) for n, data in changes.items()}
    raw += b"".join(pc.entry(n, data, mode) for n, (mode, data) in overlay.items())
    raw += pc.entry("TRAILER!!!")
    parts["initramfs.gz"] = gzip.compress(raw, compresslevel=9, mtime=0)
    result = pc.unpack(gzip.decompress(parts["initramfs.gz"]))
    pc.check(result == files | overlay, "unexpected effective archive delta")
    blob = b"".join(parts.values())
    pc.check(len(blob) < 128 * 1024**2 and pc.sha(blob) != PIN, "invalid payload")
    locks = [pc.ROOT / "sources.lock.json", pc.ROOT / "shell/Cargo.lock",
             pc.ROOT / "apps/repados-system/Cargo.lock", *sorted(pc.ROOT.glob("system/*/Cargo.lock"))]
    manifest = dict(version="0.2.0-alpha-r1", status="OFFLINE_ONLY", reference_sha256=PIN,
                    launch="local panel only", charging_writes=False, network_recovery=False,
                    target=TARGET, audit=audit(parts, result), python=sys.version.split()[0], zlib=zlib.ZLIB_RUNTIME_VERSION,
                    parts={n: pc.sha(v) for n, v in parts.items()},
                    overlay={n: pc.sha(v) for n, v in changes.items()},
                    locks={str(n.relative_to(pc.ROOT)): pc.sha(n.read_bytes()) for n in locks},
                    payload_sha256=pc.sha(blob), effective_entries=len(result))
    return {pc.BLOB: blob, "manifest.json": (json.dumps(manifest, indent=2, sort_keys=True)+"\n").encode()}


def main():
    os.umask(0o077)
    pc.checked(REFERENCE / pc.BLOB, PIN)
    try:
        bundle = assemble(BUILD / "alpha-target")
        pc.check(bundle == assemble(BUILD / "alpha-repeat"), "independent rebuild differs")
        out = BUILD / "repados-v020-alpha-r1"
        if out.exists():
            pc.check(not out.is_symlink() and all((out / n).read_bytes() == v for n, v in bundle.items()),
                     "candidate exists with different contents")
        else:
            out.mkdir()
            for n, data in bundle.items():
                with (out / n).open("xb") as f:
                    f.write(data)
                pc.checked(out / n, pc.sha(data))
        print(out, bundle["manifest.json"].decode())
    finally:
        pc.checked(REFERENCE / pc.BLOB, PIN)
        print("R2 verified", PIN)


if __name__ == "__main__":
    main()
