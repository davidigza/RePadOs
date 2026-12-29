import gzip
import hashlib
import json
import os
import re
import subprocess as sp
from pathlib import Path

import phase39c_integrated as base

ROOT = base.ROOT
os.chdir(ROOT)

OUT = ROOT / "build/phase39d-process-guest"
OUT.mkdir(parents=True, exist_ok=True)

EXPECTED = (
    "ace5c67076a247b6e2b9add829f63ffb7"
    "5c1731f5e91eebc8d46500ad97f44b4"
)

CYCLES = 24
FRAME_BYTES = 12_582_912

def prepare():
    artifacts = Path(
        "logs/phase39d-process-artifacts.jsonl"
    )

    executables = []

    for line in artifacts.read_text().splitlines():
        item = json.loads(line)

        if (
            item.get("reason") == "compiler-artifact"
            and item.get("executable")
        ):
            executables.append(
                Path(item["executable"])
            )

    assert len(executables) == 1, executables

    binary = executables[0].read_bytes()

    base.pc.arm64(binary)

    digest = hashlib.sha256(binary).hexdigest()

    assert digest == EXPECTED, digest

    print("PROCESS_BINARY_PIN_OK", digest)

    init = OUT / "init"

    sp.run([
        "zig", "cc",
        "-target", "aarch64-linux-musl",
        "-static", "-Os",
        "-Wall", "-Werror",
        "scripts/phase39d/init_surface_process.c",
        "-o", str(init),
    ], check=True)

    base.pc.arm64(init.read_bytes())

    chunks = [
        base.pc.entry("proc", b"", 0o040755),
        base.pc.entry("dev", b"", 0o040755),
        base.pc.entry("tmp", b"", 0o041777),
        base.pc.entry(
            "init", init.read_bytes(), 0o100755
        ),
        base.pc.entry(
            "process-probe", binary, 0o100755
        ),
        base.pc.entry("TRAILER!!!"),
    ]

    raw = b"".join(chunks)

    base.pc.unpack(raw)

    image = gzip.compress(
        raw,
        compresslevel=2,
        mtime=0,
    )

    path = OUT / "surface-process.gz"

    path.write_bytes(image)

    print(
        "INITRAMFS_OK",
        path,
        len(image),
        hashlib.sha256(image).hexdigest(),
        flush=True,
    )

    return path

def boot(image):
    command = [
        str(base.Q),
        "-nodefaults",
        "-no-user-config",
        "-no-reboot",
        "-display", "none",
        "-monitor", "none",
        "-serial", "stdio",
        "-nic", "none",
        "-machine", "virt-11.0",
        "-accel", "hvf",
        "-cpu", "host",
        "-smp", "3",
        "-m", "2048",
        "-kernel", str(base.K),
        "-initrd", str(image),
        "-append",
        "console=ttyAMA0 rdinit=/init "
        "panic=1 loglevel=4 random.trust_cpu=on",
    ]

    result = sp.run(
        command,
        stdin=sp.DEVNULL,
        stdout=sp.PIPE,
        stderr=sp.STDOUT,
        timeout=120,
    )

    output = result.stdout.decode(
        errors="replace"
    )

    output = output.replace(
        "\r\n", "\n"
    ).replace("\r", "\n")

    print(output, flush=True)

    result.check_returncode()

    lines = output.splitlines()

    markers = [
        "PROCESS_GUEST_READY",
        "PROCESS_NO_DESCRIPTOR_LEAKS",
        "PROCESS_SURVIVES_PRODUCER_EXIT",
        "PROCESS_PROBE_PASS",
        "PROCESS_GUEST_NO_ORPHANS",
        "PHASE39D1D5B5C_GUEST_PASS",
        (
            f"PROCESS_TRANSFER_OK cycles={CYCLES} "
            f"bytes={CYCLES * FRAME_BYTES}"
        ),
    ]

    for marker in markers:
        assert marker in lines, marker

    supervisor = re.findall(
        r"^SUPERVISOR_READY pid=(\d+) fds=(\d+)$",
        output,
        re.M,
    )

    assert len(supervisor) == 1

    supervisor_pid = int(supervisor[0][0])

    producers = re.findall(
        r"^PRODUCER_OK pid=(\d+) cycle=(\d+)$",
        output,
        re.M,
    )

    frames = re.findall(
        r"^PROCESS_FRAME_OK cycle=(\d+) "
        r"producer_pid=(\d+) bytes=(\d+)$",
        output,
        re.M,
    )

    assert len(producers) == CYCLES, producers
    assert len(frames) == CYCLES, frames

    producer_by_cycle = {
        int(cycle): int(pid)
        for pid, cycle in producers
    }

    assert set(producer_by_cycle) == set(
        range(CYCLES)
    )

    verified_cycles = set()

    for cycle, pid, size in frames:
        cycle = int(cycle)
        pid = int(pid)
        size = int(size)

        assert cycle not in verified_cycles
        assert pid != supervisor_pid
        assert pid == producer_by_cycle[cycle]
        assert size == FRAME_BYTES

        verified_cycles.add(cycle)

    assert verified_cycles == set(range(CYCLES))

    timings = re.findall(
        r"^PROCESS_TIMING_US p50=(\d+) "
        r"p95=(\d+) max=(\d+)$",
        output,
        re.M,
    )

    assert len(timings) == 1

    p50, p95, maximum = map(int, timings[0])

    assert 0 < p50 <= p95 <= maximum

    print("ALL_24_PROCESS_CYCLES_VERIFIED")
    print("INDEPENDENT_PROCESS_IDS_OK")
    print("TOTAL_BYTES_VERIFIED", CYCLES * FRAME_BYTES)
    print("TOTAL_PIXELS_VERIFIED", CYCLES * FRAME_BYTES // 4)

    print(
        f"PROCESS_TIMING_MS "
        f"p50={p50 / 1000:.3f} "
        f"p95={p95 / 1000:.3f} "
        f"max={maximum / 1000:.3f}"
    )

if __name__ == "__main__":
    base.verify()

    try:
        image = prepare()
        boot(image)
    finally:
        base.verify()

    print("PHASE39D1D5B5C_VALIDATION_PASS")
    print("NO_DEVICE_COMMANDS_EXECUTED")
