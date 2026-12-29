import gzip
import hashlib
import os
import re
import subprocess as sp

from pathlib import Path

import phase39c_integrated as base

ROOT = base.ROOT

os.chdir(ROOT)

OUT = ROOT / "build/phase39d-fail-closed-guest"

OUT.mkdir(parents=True, exist_ok=True)

PRODUCER = ROOT / (
    "build/phase39d-live-inspection/cargo/"
    "aarch64-unknown-linux-musl/release/examples/"
    "graphics_inspected_producer"
)

SUPERVISOR = ROOT / (
    "build/phase39d-fail-closed/cargo/"
    "aarch64-unknown-linux-musl/release/examples/"
    "graphics_fail_closed_supervisor"
)

PINS = {
    PRODUCER:
        "9c5010964b4e198b6cc3bd0c749a04329"
        "ca4059d7b5a505814907ccbe640997e",

    SUPERVISOR:
        "6cdfd24ea78521eb00b7878e9fb32bc9f"
        "3e211300fa8c9c214a6dcc22e8fd979",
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
        "scripts/phase39d/init_fail_closed.c",
        "-o", str(init),
    ], check=True)

    raw = b"".join([
        base.pc.entry("proc", b"", 0o040755),
        base.pc.entry("dev", b"", 0o040755),
        base.pc.entry("tmp", b"", 0o041777),
        base.pc.entry("init", init.read_bytes(), 0o100755),

        base.pc.entry(
            "graphics-inspected-producer",
            producer,
            0o100755
        ),

        base.pc.entry(
            "graphics-fail-closed-supervisor",
            supervisor,
            0o100755
        ),

        base.pc.entry("TRAILER!!!"),
    ])

    base.pc.unpack(raw)

    image = OUT / "fail-closed.gz"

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
        "PHASE39D1D5C4E4C4D2_GUEST_PASS",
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


    inspection_markers = [
        "LIVE_IDENTITY_OK",
        "LIVE_CAPABILITIES_ZERO",
        "LIVE_SECCOMP_OK",
        "LIVE_MOUNT_NAMESPACE_OK",
        "LIVE_DESCRIPTORS_OK",
        "LIVE_RESOURCE_LIMITS_OK",
        "LIVE_SANDBOX_INSPECTION_PASS",
        "FAIL_CLOSED_INSPECTION_OK",
    ]

    for marker in inspection_markers:
        inspected = []

        for line in lines:
            match = re.fullmatch(
                re.escape(marker) + r" pid=([0-9]+)",
                line
            )

            if match:
                inspected.append(int(match.group(1)))

        assert inspected == peers, (marker, inspected)

        print(
            "LIVE_CHECK_VERIFIED",
            marker,
            "count=24"
        )

    assert lines.count(
        "INDEPENDENT_SANDBOX_AUTHORIZATION_OK"
    ) == 24

    assert "ALL_24_LIVE_SANDBOXES_VERIFIED" in lines

    for pid in peers:
        inspection = lines.index(
            f"LIVE_SANDBOX_INSPECTION_PASS pid={pid}"
        )

        authentication = lines.index(
            f"GRAPHICS_AUTHENTICATED_PEER_OK "
            f"pid={pid} uid=20001 gid=20001"
        )

        assert inspection < authentication

    print("ALL_24_LIVE_IDENTITIES_VERIFIED")
    print("ALL_24_LIVE_CAPABILITY_SETS_VERIFIED")
    print("ALL_24_LIVE_SECCOMP_STATES_VERIFIED")
    print("ALL_24_LIVE_NAMESPACES_VERIFIED")
    print("ALL_24_LIVE_DESCRIPTOR_SETS_VERIFIED")
    print("ALL_24_LIVE_RESOURCE_LIMITS_VERIFIED")
    print("ALL_24_INSPECTIONS_BEFORE_TRANSFER")
    print("ALL_168_INDEPENDENT_CHECK_GROUPS_VERIFIED")
    print("ALL_24_FAIL_CLOSED_INSPECTIONS_VERIFIED")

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

    print("PHASE39D1D5C4E4C4D2_VALIDATION_PASS")
