"""Offline baseline and evidence audit. Never execute historical test scripts."""
import re
import shutil
import subprocess as sp
import zlib
from pathlib import Path
import phase39c_integrated as base

OOM = {
    Path("scripts/phase39d/init_oom_isolation.c"): "93b7ea9333cf48cfcf43970ff1afcceb63469071d561310d5d7d0eedc6813fe8",
    Path("build/phase39d-oom-isolation-r1/init.c"): "ccb7c1ff436a061953bcc8f4dde7802eb472ee52a046d969bf5bae46418f5597",
}
LOG = Path("logs/phase39d-4e5d4b-r1-oom-diagnostics.log")
check = base.pc.check


def verify():
    base.verify()
    check(len(base.PINS) == 10, "unexpected protected inventory")
    for path, digest in OOM.items():
        base.pc.checked(path, digest)
        print("SOURCE_CHECKPOINT", path, digest)
    for suffix, log in [("", "phase39d-4e5d4be-oom-isolation.log"), ("-r1", LOG.name)]:
        lines = Path("logs", log).read_text().splitlines()
        for name, prefix in [("init", "OOM_INIT_ARM64_OK"), ("initramfs.cpio.gz", "OOM_INITRAMFS_READY")]:
            digest, = [s.split()[1] for s in lines if s.startswith(prefix+" ")]
            base.pc.checked(Path("build/phase39d-oom-isolation"+suffix, name), digest)
            print("HISTORICAL_PIN", suffix, name, digest)


def audit():
    verify()
    for command in ["git status -sb", "rustc -Vv", "cargo -V", "rustup target list --installed",
                    "zig version", "cargo-zigbuild --version"]:
        sp.run(command.split(), timeout=10, check=True)
    for tool in ["clang","zig","aarch64-linux-musl-gcc","aarch64-linux-gnu-gcc"]:
        print(tool,shutil.which(tool))
    kernel = base.K.read_bytes()
    config = zlib.decompress(kernel[kernel.index(b"IKCFG_ST")+8:],31).decode()
    for line in config.splitlines():
        if re.search(r"CONFIG_(MEMCG|CGROUP|SECCOMP|MEMFD|SWAP|USER_NS|NAMESPACES)",line):
            print(line)
    text = LOG.read_text()
    guest = text.split("===== ARM64 OOM DIAGNOSTIC GUEST =====",1)[1].split("reboot: Power down",1)[0]
    src = list(OOM)[1].read_text()
    for item in """OOM_BAD_MEMORY_HIGH_DISABLED OOM_DEFECTIVE_APPLICATION_SIGKILL
            OOM_MEMORY_LIMIT_ENFORCED OOM_HEALTHY_APPLICATION_SURVIVED OOM_HEALTHY_MEMORY_INTEGRITY_OK
            OOM_SUPERVISOR_SURVIVED OOM_RECOVERY_SUCCESS OOM_NO_ORPHANS OOM_CGROUPS_REMOVED
            PHASE4E5D4BE_GUEST_PASS""".split():
        check(item in guest.splitlines() and item in src, item)
        print("SOURCE_AND_GUEST",item)
    for marker in ["PHASE4E5D4B_R1_OOM_VALIDATION_PASS","NO_DEVICE_COMMANDS_EXECUTED"]:
        check(marker in text.splitlines(),marker)
        print("HOST_ONLY",marker)
    victims = re.findall(r"Killed process (\d+)", guest)
    member, = re.findall(r"OOM_MEMBERSHIP_OK pid=(\d+) group=/sys/fs/cgroup/repados-bad",guest)[:1]
    check(set(victims)=={member} and "OOM_DEFECTIVE_WAIT_STATUS 9" in guest, "PID mismatch")
    print("R1 kernel records",victims,"unique PIDs",len(set(victims)))
    print(re.search(r"OOM_BAD_EVENTS .*",guest).group())
    for field in """cgroup.controllers cgroup.subtree_control cgroup.procs cgroup.events
            memory.current memory.max memory.high memory.peak memory.events memory.events.local
            memory.stat memory.swap.max memory.oom.group pids.max pids.current pids.events cgroup.kill""".split():
        hits = []
        for pattern in ["scripts/phase39d/*.c","system/repados-*/src/*.rs","system/repados-sandbox/examples/*.rs","build/phase39d-cgroup-*/init.c"]:
            for f in Path(".").glob(pattern):
                if field in f.read_text():
                    hits.append(str(f))
        print("USAGE",field,sorted(hits))
    verify()


if __name__ == "__main__":
    audit()
