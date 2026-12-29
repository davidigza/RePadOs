import gzip
import hashlib
import os
import re
import subprocess as sp

from pathlib import Path

import phase39c_integrated as base

ROOT = base.ROOT

os.chdir(ROOT)

OUT = ROOT / "build/phase39d-authenticated-transfer-guest"

OUT.mkdir(parents=True, exist_ok=True)

PRODUCER = ROOT / (
    "build/phase39d-graphics-transfer/cargo/"
    "aarch64-unknown-linux-musl/release/examples/"
    "graphics_transfer_probe"
)

SUPERVISOR = ROOT / (
    "build/phase39d-graphics-authenticated/cargo/"
    "aarch64-unknown-linux-musl/release/examples/"
    "graphics_authenticated_probe"
)

PINS = {
    PRODUCER:
        "dbf1f5600d862e90dc4d9b7914386fd3f"
        "48b93373d0fa5c00512c683d8674d97",

    SUPERVISOR:
        "31a7824f81530d0ac6de1ed829d1a0e0"
        "c62f5aa700d691c3cf544c27e46c6144",
}


def verified_binary(path):
    data = path.read_bytes()

    base.pc.arm64(data)

    actual = hashlib.sha256(data).hexdigest()

    assert actual == PINS[path], (path, actual)

    print("BINARY_PIN_OK", path.name, actual)

    return data


def prepare():
    producer = verified_binary(PRODUCER)
    supervisor = verified_binary(SUPERVISOR)

    init = OUT / "init"

    sp.run([
        "zig", "cc",
        "-target", "aarch64-linux-musl",
        "-static",
        "-Os",
        "-Wall",
        "-Werror",
        "scripts/phase39d/init_authenticated_transfer.c",
        "-o", str(init),
    ], check=True)

    raw = b"".join([
        base.pc.entry("proc", b"", 0o040755),
        base.pc.entry("dev", b"", 0o040755),
        base.pc.entry("tmp", b"", 0o041777),
        base.pc.entry("init", init.read_bytes(), 0o100755),

        base.pc.entry(
            "graphics-transfer-probe",
            producer,
            0o100755
        ),

        base.pc.entry(
            "graphics-authenticated-probe",
            supervisor,
            0o100755
        ),

        base.pc.entry("TRAILER!!!"),
    ])

    base.pc.unpack(raw)

    image = OUT / "authenticated-transfer.gz"

    image.write_bytes(
        gzip.compress(raw, compresslevel=2, mtime=0)
    )

    print("AUTHENTICATED_INITRAMFS_READY", image)

    return image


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
        "console=ttyAMA0 rdinit=/init panic=1 "
        "loglevel=4 random.trust_cpu=on",
    ]

    print("HVF_ONLY ARM64 2048 MiB 3 vCPU", flush=True)

    result = sp.run(
        command,
        stdin=sp.DEVNULL,
        stdout=sp.PIPE,
        stderr=sp.STDOUT,
        timeout=120,
    )

    output = result.stdout.decode(errors="replace")

    output = output.replace("\r\n", "\n").replace("\r", "\n")

    print(output, flush=True)

    result.check_returncode()

    lines = output.splitlines()

    markers = [
        "AUTHENTICATED_TRANSFER_GUEST_READY",
        "AUTHENTICATED_SUPERVISOR_EXIT_OK",
        "AUTHENTICATED_PARENT_IDENTITY_OK",
        "AUTHENTICATED_TRANSFER_NO_ORPHANS",
        "GRAPHICS_AUTHENTICATED_TRANSFER_PASS",
        "GRAPHICS_ISOLATED_TRANSFER_PASS",
        "GRAPHICS_SUPERVISOR_IDENTITY_OK",
        "PROCESS_TRANSFER_OK cycles=24 bytes=301989888",
        "PROCESS_NO_DESCRIPTOR_LEAKS",
        "PROCESS_SURVIVES_PRODUCER_EXIT",
        "PROCESS_PROBE_PASS",
        "PHASE39D1D5C4E4B_GUEST_PASS",
    ]

    for marker in markers:
        assert marker in lines, marker

    peers = []
    frames = []

    for line in lines:
        match = re.fullmatch(
            r"GRAPHICS_AUTHENTICATED_PEER_OK "
            r"pid=([0-9]+) uid=20001 gid=20001",
            line
        )

        if match:
            peers.append(int(match.group(1)))

        match = re.fullmatch(
            r"PROCESS_FRAME_OK cycle=([0-9]+) "
            r"producer_pid=([0-9]+) bytes=([0-9]+)",
            line
        )

        if match:
            frames.append(tuple(map(int, match.groups())))

    assert len(peers) == 24, peers
    assert len(set(peers)) == 24

    assert len(frames) == 24, frames

    assert [f[0] for f in frames] == list(range(24))

    assert [f[1] for f in frames] == peers

    assert all(f[2] == 12582912 for f in frames)

    assert lines.count(
        "GRAPHICS_DESCRIPTOR_SENT_UNDER_SECCOMP"
    ) == 24

    assert lines.count(
        "GRAPHICS_TRANSFER_PRODUCER_PASS"
    ) == 24

    print("ALL_24_KERNEL_IDENTITIES_VERIFIED")
    print("ALL_24_AUTHENTICATED_SURFACES_VERIFIED")
    print("ALL_75497472_PIXELS_VERIFIED")
    print("AUTHENTICATED_PID_UID_GID_MATCH")
    print("AUTHENTICATED_TRANSFER_NO_DESCRIPTOR_LEAKS")


if __name__ == "__main__":
    base.verify()

    try:
        boot(prepare())
    finally:
        base.verify()

        for path in PINS:
            verified_binary(path)

    print("PHASE39D1D5C4E4B_VALIDATION_PASS")
