import gzip
import hashlib
import io
import re
import subprocess as sp
from pathlib import Path

import phase39c_integrated as base

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "build/phase39d-deadline-supervisor-guest"

TARGET = "cargo/aarch64-unknown-linux-musl/release/examples"

PINS = {
    "graphics-deadline-supervisor": (
        f"build/phase39d-deadline/{TARGET}/graphics_deadline_supervisor",
        "5f793e3ea63ade7fec0a8e7ef3f0caf4e673c53c9eb13d15c42b4ce9eb1e21ed"
    ),
    "graphics-inspected-producer": (
        f"build/phase39d-live-inspection/{TARGET}/graphics_inspected_producer",
        "9c5010964b4e198b6cc3bd0c749a04329ca4059d7b5a505814907ccbe640997e"
    ),
    "graphics-defective-uid": (
        f"build/phase39d-defective-identity/{TARGET}/graphics_defective_uid",
        "74b5670dd34c46d01a3027a5f36e72c16a8dfc4d8ea17510adbbab8b0b75d4f2"
    ),
    "graphics-defective-gid": (
        f"build/phase39d-defective-identity/{TARGET}/graphics_defective_gid",
        "732dfc19e6f788c2a1937e714c6df85ec50ed9c91b6aafe565f6828496d23055"
    ),
    "graphics-defective-namespace": (
        f"build/phase39d-defective-identity/{TARGET}/graphics_defective_namespace",
        "76d81f7d021ccd6249a754caeedded685476816b21386a7e9c339a33a9bb81ed"
    ),
}

def verify():
    base.verify()

    for name, (relative, expected) in PINS.items():
        path = ROOT / relative
        actual = hashlib.sha256(path.read_bytes()).hexdigest()

        assert actual == expected, (
            "Artifact mismatch", name, actual
        )

        print("IDENTITY_PIN_OK", name, actual)

def prepare():
    OUT.mkdir(parents=True, exist_ok=True)

    source = (
        ROOT / "scripts/phase39d/init_fail_closed.c"
    ).read_text()

    old = '"/graphics-fail-closed-supervisor"'
    new = '"/graphics-deadline-supervisor"'

    assert old in source
    source = source.replace(old, new)

    init_source = OUT / "init.c"
    init_source.write_text(source)

    init = OUT / "init"

    sp.run([
        "zig", "cc",
        "-target", "aarch64-linux-musl",
        "-static", "-O2",
        str(init_source),
        "-o", str(init)
    ], check=True)

    entries = [
        ("proc", 0o040755, b""),
        ("dev", 0o040755, b""),
        ("tmp", 0o041777, b""),
        ("init", 0o100755, init.read_bytes()),
    ]

    for name, (relative, _) in PINS.items():
        entries.append((
            name,
            0o100755,
            (ROOT / relative).read_bytes()
        ))

    entries.append(("TRAILER!!!", 0, b""))

    archive = io.BytesIO()

    def align():
        archive.write(b"\0" * ((-archive.tell()) % 4))

    for ino, (name, mode, payload) in enumerate(entries, 1):
        filename = name.encode() + b"\0"

        fields = [
            ino, mode, 0, 0, 1, 0,
            len(payload),
            0, 0, 0, 0,
            len(filename), 0
        ]

        archive.write(b"070701")
        archive.write(
            "".join(f"{v:08x}" for v in fields).encode()
        )
        archive.write(filename)
        align()
        archive.write(payload)
        align()

    image = OUT / "initramfs.cpio.gz"

    image.write_bytes(
        gzip.compress(archive.getvalue(), mtime=0)
    )

    print("IDENTITY_INITRAMFS_OK", image)
    print("INITRAMFS_BYTES", image.stat().st_size)

    return image

def validate(output):
    forbidden = [
        "SECURITY_FAILURE",
        "panicked at",
        "Kernel panic",
    ]

    for marker in forbidden:
        assert marker not in output, marker

    required = [
        "IDENTITY_SESSIONS_OK total=6",
        "IDENTITY_REJECTIONS_OK total=3",
        "IDENTITY_RECOVERIES_OK total=3",
        "IDENTITY_NO_DESCRIPTOR_LEAKS",
        "IDENTITY_NO_CHILDREN_LEFT",
        "IDENTITY_SUPERVISOR_PASS",
        "AUTHENTICATED_SUPERVISOR_EXIT_OK",
        "AUTHENTICATED_PARENT_IDENTITY_OK",
        "AUTHENTICATED_TRANSFER_NO_ORPHANS",
    ]

    for marker in required:
        assert marker in output, ("Missing marker", marker)

    cleanup = re.findall(
        r"IDENTITY_CLEANUP_OK cycle=(\d+) pid=(\d+)",
        output
    )

    assert [int(c) for c, _ in cleanup] == list(range(6))

    pids = {int(c): pid for c, pid in cleanup}
    assert len(set(pids.values())) == 6

    rejected = {
        0: "WRONG_ACTUAL_UID",
        2: "WRONG_ACTUAL_GID",
        4: "SHARED_NAMESPACE",
    }

    assert output.count("IDENTITY_REJECTION_OK case=") == 3
    assert output.count("AUTHORIZATION_WITHHELD pid=") == 3
    assert output.count("PROCESS_FRAME_OK cycle=") == 3
    assert output.count("IDENTITY_RECOVERY_OK cycle=") == 3

    for cycle, reason in rejected.items():
        pid = pids[cycle]

        rejection = (
            f"IDENTITY_REJECTION_OK case={reason} pid={pid}"
        )

        withheld = f"AUTHORIZATION_WITHHELD pid={pid}"
        cleaned = f"IDENTITY_CLEANUP_OK cycle={cycle} pid={pid}"

        assert rejection in output
        assert withheld in output
        assert cleaned in output

        assert (
            output.index(rejection)
            < output.index(withheld)
            < output.index(cleaned)
        )

        assert (
            f"FAIL_CLOSED_INSPECTION_OK pid={pid}\n"
            not in output
        )

        print("VERIFIED_REJECTION", cycle, reason, pid)

    groups = [
        "LIVE_IDENTITY_OK",
        "LIVE_CAPABILITIES_ZERO",
        "LIVE_SECCOMP_OK",
        "LIVE_MOUNT_NAMESPACE_OK",
        "LIVE_DESCRIPTORS_OK",
        "LIVE_RESOURCE_LIMITS_OK",
        "LIVE_SANDBOX_INSPECTION_PASS",
        "FAIL_CLOSED_INSPECTION_OK",
    ]

    for cycle in [1, 3, 5]:
        pid = pids[cycle]

        for group in groups:
            assert f"{group} pid={pid}\n" in output

        frame = (
            f"PROCESS_FRAME_OK cycle={cycle} "
            f"producer_pid={pid} bytes=12582912"
        )

        recovery = f"IDENTITY_RECOVERY_OK cycle={cycle}"

        assert frame in output
        assert recovery in output

        assert (
            output.index(
                f"IDENTITY_CLEANUP_OK cycle={cycle-1} "
            )
            < output.index(frame)
            < output.index(recovery)
        )

        print("VERIFIED_RECOVERY", cycle, pid)

    created = re.findall(
        r"SESSION_DEADLINE_CREATED cycle=(\d+) budget_ms=(\d+)",
        output,
    )

    completed = re.findall(
        r"SESSION_DEADLINE_OK cycle=(\d+) elapsed_us=(\d+)",
        output,
    )

    assert len(created) == 6
    assert len(completed) == 6

    assert [int(c) for c, _ in created] == list(range(6))
    assert [int(c) for c, _ in completed] == list(range(6))

    assert all(int(budget) == 1000 for _, budget in created)

    durations = []

    for cycle, elapsed in completed:
        cycle = int(cycle)
        elapsed = int(elapsed)

        assert 0 < elapsed < 1_000_000, (
            "Session exceeded deadline",
            cycle,
            elapsed,
        )

        start_marker = (
            f"SESSION_DEADLINE_CREATED cycle={cycle} "
            "budget_ms=1000"
        )

        cleanup_marker = (
            f"IDENTITY_CLEANUP_OK cycle={cycle} "
            f"pid={pids[cycle]}"
        )

        finish_marker = (
            f"SESSION_DEADLINE_OK cycle={cycle} "
            f"elapsed_us={elapsed}"
        )

        assert (
            output.index(start_marker)
            < output.index(cleanup_marker)
            < output.index(finish_marker)
        )

        if cycle < 5:
            assert output.index(finish_marker) < output.index(
                f"SESSION_DEADLINE_CREATED cycle={cycle + 1} "
                "budget_ms=1000"
            )

        durations.append(elapsed)

        print(
            "VERIFIED_SESSION_DEADLINE",
            f"cycle={cycle}",
            f"elapsed_us={elapsed}",
            f"remaining_us={1_000_000 - elapsed}",
        )

    assert output.count(
        "INDEPENDENT_SANDBOX_AUTHORIZATION_OK"
    ) == 3

    durations.sort()

    print("DEADLINE_SESSIONS_OK total=6")
    print("DEADLINE_BUDGET_OK budget_ms=1000")
    print("DEADLINE_CLEANUP_ORDER_OK total=6")

    print(
        "DEADLINE_TIMING_US",
        f"min={durations[0]}",
        f"median={(durations[2] + durations[3]) / 2:.1f}",
        f"max={durations[-1]}",
    )

    print(
        "DEADLINE_MAX_BUDGET_USAGE_PERCENT",
        f"{durations[-1] / 10000:.3f}",
    )

    print("VERIFIED_SESSIONS total=6")
    print("VERIFIED_REJECTIONS total=3")
    print("VERIFIED_RECOVERIES total=3")
    print("VERIFIED_ACCEPTED_BYTES total=37748736")
    print("VERIFIED_ACCEPTED_PIXELS total=9437184")

def main():
    verify()
    image = prepare()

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
        "console=ttyAMA0 rdinit=/init panic=1 loglevel=4"
    ]

    print("===== ARM64 GUEST =====", flush=True)

    result = sp.run(
        command,
        stdout=sp.PIPE,
        stderr=sp.STDOUT,
        text=True,
        timeout=120
    )

    print(result.stdout)

    assert result.returncode == 0, result.returncode

    validate(result.stdout)
    verify()

    print("PHASE39D1D5C4E4C4E4C_VALIDATION_PASS")
    print("NO_DEVICE_COMMANDS_EXECUTED")

if __name__ == "__main__":
    main()
