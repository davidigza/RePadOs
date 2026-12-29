import gzip
import hashlib
import io
import re
import subprocess as sp
from pathlib import Path

import phase39c_integrated as base

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "build/phase39d-recovery-guest"

TARGET = "cargo/aarch64-unknown-linux-musl/release/examples"


PINS = {
    "graphics-recovery-supervisor": (
        f"build/phase39d-recovery-supervisor/{TARGET}/graphics_recovery_supervisor",
        "2538370abd3245f24faa93f597f232126f80137017160b40bce8838d6f091855"
    ),
    "graphics-inspected-producer": (
        f"build/phase39d-live-inspection/{TARGET}/graphics_inspected_producer",
        "9c5010964b4e198b6cc3bd0c749a04329ca4059d7b5a505814907ccbe640997e"
    ),
    "graphics-stall-before-sandbox": (
        f"build/phase39d-fault-recovery/{TARGET}/graphics_stall_before_sandbox",
        "655c200f8edca63f27baf2ced168ad4b4d532cb43e0c73817bf2a4b5fc6f400c"
    ),
    "graphics-stall-after-authorization": (
        f"build/phase39d-fault-recovery/{TARGET}/graphics_stall_after_authorization",
        "683da56ce3e1a368228682e8d4cbc0cc1d7a78a6cb802a8a0bf4e9eade072b15"
    ),
    "graphics-exit-prematurely": (
        f"build/phase39d-fault-recovery/{TARGET}/graphics_exit_prematurely",
        "ab2f8b4cd6623881bb2823177f49e3c3284da3e32ab954654864adbf94599a3e"
    ),
    "graphics-stall-after-transfer": (
        f"build/phase39d-fault-recovery/{TARGET}/graphics_stall_after_transfer",
        "acaeab2e4ed1378460f3872608237b0a5676b99f32ce19acbf06fc9f53874e58"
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
    new = '"/graphics-recovery-supervisor"'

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
    for marker in [
        "SECURITY_FAILURE",
        "panicked at",
        "Kernel panic",
    ]:
        assert marker not in output, marker

    required = [
        "RECOVERY_SESSIONS_OK total=8",
        "RECOVERY_FAULTS_OK total=4",
        "RECOVERY_SUCCESSES_OK total=4",
        "RECOVERY_NO_DESCRIPTOR_LEAKS",
        "RECOVERY_NO_CHILDREN_LEFT",
        "RECOVERY_SUPERVISOR_PASS",
        "AUTHENTICATED_SUPERVISOR_EXIT_OK",
        "AUTHENTICATED_PARENT_IDENTITY_OK",
        "AUTHENTICATED_TRANSFER_NO_ORPHANS",
    ]

    for marker in required:
        assert marker in output, ("Missing marker", marker)

    created = re.findall(
        r"SESSION_DEADLINE_CREATED cycle=(\d+) budget_ms=(\d+)",
        output,
    )

    assert created == [
        (str(cycle), "1000")
        for cycle in range(8)
    ]

    cleanup = re.findall(
        r"RECOVERY_CLEANUP_OK cycle=(\d+) pid=(\d+) cleanup_us=(\d+)",
        output,
    )

    assert [int(c) for c, _, _ in cleanup] == list(range(8))

    pids = {
        int(c): int(pid)
        for c, pid, _ in cleanup
    }

    assert len(set(pids.values())) == 8

    cleanup_times = [
        int(elapsed)
        for _, _, elapsed in cleanup
    ]

    starts = list(re.finditer(
        r"SESSION_DEADLINE_CREATED cycle=\d+ budget_ms=1000",
        output,
    ))

    assert len(starts) == 8

    sessions = {}

    for cycle, match in enumerate(starts):
        end = (
            starts[cycle + 1].start()
            if cycle < 7
            else len(output)
        )

        sessions[cycle] = output[match.start():end]

    faults = {
        0: (
            "BEFORE_SANDBOX",
            "INSPECTION",
            "FAULT_BEFORE_SANDBOX_READY",
        ),
        2: (
            "AFTER_AUTHORIZATION",
            "RECEPTION",
            "FAULT_AFTER_AUTHORIZATION_READY",
        ),
        4: (
            "PREMATURE_EXIT",
            "INSPECTION",
            "FAULT_PREMATURE_EXIT_READY",
        ),
        6: (
            "AFTER_TRANSFER",
            "TERMINATION",
            "FAULT_AFTER_TRANSFER_READY",
        ),
    }

    timeout_times = []

    for cycle, (case, stage, ready) in faults.items():
        session = sessions[cycle]

        assert ready in session, (cycle, ready)

        result = re.findall(
            r"RECOVERY_FAULT_OK cycle=(\d+) case=(\w+) stage=(\w+) execution_us=(\d+)",
            session,
        )

        assert len(result) == 1

        c, actual_case, actual_stage, elapsed = result[0]

        assert int(c) == cycle
        assert actual_case == case
        assert actual_stage == stage

        elapsed = int(elapsed)

        if case == "PREMATURE_EXIT":
            assert 0 < elapsed < 1_000_000
        else:
            assert 1_000_000 <= elapsed < 1_250_000, (
                "Unexpected timeout duration",
                cycle,
                elapsed,
            )

            timeout_times.append(elapsed)

        assert "PROCESS_FRAME_OK" not in session
        assert "RECOVERY_SUCCESS" not in session

        assert (
            session.index(ready)
            < session.index("RECOVERY_CLEANUP_OK")
            < session.index("RECOVERY_FAULT_OK")
        )

        if cycle in [0, 4]:
            assert "RECOVERY_AUTHORIZATION_SENT" not in session
            assert "INDEPENDENT_SANDBOX_AUTHORIZATION_OK" not in session
            assert "RECOVERY_SURFACE_PENDING" not in session

        elif cycle == 2:
            assert "RECOVERY_AUTHORIZATION_SENT" in session
            assert "INDEPENDENT_SANDBOX_AUTHORIZATION_OK" in session
            assert "RECOVERY_SURFACE_PENDING" not in session

        elif cycle == 6:
            assert "RECOVERY_AUTHORIZATION_SENT" in session
            assert "INDEPENDENT_SANDBOX_AUTHORIZATION_OK" in session
            assert "GRAPHICS_DESCRIPTOR_SENT_UNDER_SECCOMP" in session
            assert "RECOVERY_SURFACE_PENDING" in session

        print(
            "VERIFIED_FAULT",
            f"cycle={cycle}",
            f"case={case}",
            f"stage={stage}",
            f"execution_us={elapsed}",
        )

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

    for cycle in [1, 3, 5, 7]:
        session = sessions[cycle]
        pid = pids[cycle]

        for group in groups:
            assert f"{group} pid={pid}\n" in session

        frame = (
            f"PROCESS_FRAME_OK cycle={cycle} "
            f"producer_pid={pid} bytes=12582912"
        )

        success = f"RECOVERY_SUCCESS cycle={cycle}"

        assert frame in session
        assert success in session
        assert "RECOVERY_FAULT_OK" not in session

        assert (
            session.index(frame)
            < session.index("RECOVERY_CLEANUP_OK")
            < session.index(success)
        )

        print(
            "VERIFIED_RECOVERY",
            f"cycle={cycle}",
            f"pid={pid}",
        )

    assert output.count("PROCESS_FRAME_OK cycle=") == 4
    assert output.count("RECOVERY_SUCCESS cycle=") == 4
    assert output.count("RECOVERY_FAULT_OK cycle=") == 4

    assert output.count(
        "INDEPENDENT_SANDBOX_AUTHORIZATION_OK"
    ) == 6

    assert output.count(
        "RECOVERY_SURFACE_PENDING cycle="
    ) == 5

    assert output.count(
        "GRAPHICS_TRANSFER_PRODUCER_PASS"
    ) == 4

    print("VERIFIED_SESSIONS total=8")
    print("VERIFIED_FAULTS total=4")
    print("VERIFIED_TIMEOUTS total=3")
    print("VERIFIED_PREMATURE_EXITS total=1")
    print("VERIFIED_RECOVERIES total=4")
    print("VERIFIED_CLEANUPS total=8")
    print("VERIFIED_ACCEPTED_BYTES total=50331648")
    print("VERIFIED_ACCEPTED_PIXELS total=12582912")

    print(
        "TIMEOUT_TIMING_US",
        f"min={min(timeout_times)}",
        f"max={max(timeout_times)}",
    )

    print(
        "CLEANUP_TIMING_US",
        f"min={min(cleanup_times)}",
        f"max={max(cleanup_times)}",
    )

    print("NO_FAILED_SURFACES_ACCEPTED")
    print("RECOVERY_VALIDATION_OK")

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

    print("PHASE4E4I_RECOVERY_VALIDATION_PASS")
    print("NO_DEVICE_COMMANDS_EXECUTED")

if __name__ == "__main__":
    main()
