from pathlib import Path
import gzip
import hashlib
import os
import re
import subprocess as sp

import phase39c_integrated as base

ROOT = base.ROOT

os.chdir(ROOT)

OUT = ROOT / "build/phase39d-adversarial-guest"

OUT.mkdir(parents=True, exist_ok=True)

PRODUCER = ROOT / (
    "build/phase39d-live-inspection/cargo/"
    "aarch64-unknown-linux-musl/release/examples/"
    "graphics_inspected_producer"
)

SUPERVISOR = ROOT / (
    "build/phase39d-adversarial-supervisor/cargo/"
    "aarch64-unknown-linux-musl/release/examples/"
    "graphics_adversarial_supervisor"
)

PINS = {
    PRODUCER: (
        "9c5010964b4e198b6cc3bd0c749a04329"
        "ca4059d7b5a505814907ccbe640997e"
    ),
    SUPERVISOR: (
        "d0af7756e4f0a6bfacfd174231af166e"
        "14128257ab8cbd917c3a76ea45c3e10e"
    ),
}


def verified_binary(path):
    data = path.read_bytes()

    base.pc.arm64(data)

    digest = hashlib.sha256(data).hexdigest()

    assert digest == PINS[path], path

    print("BINARY_PIN_OK", path.name, digest)

    return data


def prepare():
    producer = verified_binary(PRODUCER)
    supervisor = verified_binary(SUPERVISOR)

    source = Path(
        "scripts/phase39d/init_fail_closed.c"
    ).read_text()

    assert source.count(
        '"/graphics-fail-closed-supervisor"'
    ) == 2

    source = source.replace(
        '"/graphics-fail-closed-supervisor"',
        '"/graphics-adversarial-supervisor"'
    )

    source = source.replace(
        "PHASE39D1D5C4E4C4D2",
        "PHASE39D1D5C4E4C4E2"
    )

    init_source = OUT / "init.c"

    init_source.write_text(source)

    init = OUT / "init"

    sp.run([
        "zig", "cc",
        "-target", "aarch64-linux-musl",
        "-static",
        "-Os",
        "-Wall",
        "-Werror",
        str(init_source),
        "-o", str(init),
    ], check=True)

    base.pc.arm64(init.read_bytes())

    entries = [
        ("proc", 0o040755, b""),
        ("dev", 0o040755, b""),
        ("tmp", 0o040755, b""),
        ("init", 0o100755, init.read_bytes()),
        (
            "graphics-inspected-producer",
            0o100755,
            producer,
        ),
        (
            "graphics-adversarial-supervisor",
            0o100755,
            supervisor,
        ),
        ("TRAILER!!!", 0, b""),
    ]

    archive = bytearray()

    for inode, (name, mode, payload) in enumerate(
        entries, 1
    ):
        filename = name.encode() + b"\0"

        fields = [
            inode, mode, 0, 0, 1, 0,
            len(payload),
            0, 0, 0, 0,
            len(filename), 0,
        ]

        archive.extend(
            b"070701"
            + "".join(
                f"{value:08x}" for value in fields
            ).encode()
        )

        archive.extend(filename)
        archive.extend(b"\0" * (-len(archive) % 4))

        archive.extend(payload)
        archive.extend(b"\0" * (-len(archive) % 4))

    image = OUT / "adversarial.gz"

    image.write_bytes(
        gzip.compress(
            bytes(archive),
            compresslevel=2,
            mtime=0,
        )
    )

    print("ADVERSARIAL_INITRAMFS_READY", image)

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
        "console=ttyAMA0 rdinit=/init panic=1 loglevel=4",
    ]

    print("HVF_ONLY ARM64 2048 MiB 3 vCPU")

    result = sp.run(
        command,
        stdout=sp.PIPE,
        stderr=sp.STDOUT,
        timeout=120,
        text=True,
    )

    output = result.stdout

    print(output, flush=True)

    assert result.returncode == 0

    lines = output.splitlines()

    for marker in [
        "ADVERSARIAL_SESSIONS_OK total=6",
        "ADVERSARIAL_REJECTIONS_OK total=3",
        "ADVERSARIAL_RECOVERIES_OK total=3",
        "ADVERSARIAL_NO_DESCRIPTOR_LEAKS",
        "ADVERSARIAL_NO_CHILDREN_LEFT",
        "ADVERSARIAL_SUPERVISOR_PASS",
        "AUTHENTICATED_SUPERVISOR_EXIT_OK",
        "AUTHENTICATED_PARENT_IDENTITY_OK",
        "AUTHENTICATED_TRANSFER_NO_ORPHANS",
        "PHASE39D1D5C4E4C4E2_GUEST_PASS",
    ]:
        assert marker in lines, marker

    rejections = re.findall(
        r"^ADVERSARIAL_REJECTION_OK "
        r"case=(\w+) pid=(\d+)$",
        output,
        re.MULTILINE,
    )

    assert [case for case, _ in rejections] == [
        "WRONG_PID",
        "WRONG_UID",
        "WRONG_GID",
    ], rejections

    cleanups = re.findall(
        r"^ADVERSARIAL_CLEANUP_OK "
        r"cycle=(\d+) pid=(\d+)$",
        output,
        re.MULTILINE,
    )

    assert len(cleanups) == 6

    assert [int(cycle) for cycle, _ in cleanups] == (
        list(range(6))
    )

    assert len({
        pid for _, pid in cleanups
    }) == 6

    frames = re.findall(
        r"^PROCESS_FRAME_OK cycle=(\d+) "
        r"producer_pid=(\d+) bytes=(\d+)$",
        output,
        re.MULTILINE,
    )

    assert len(frames) == 3

    assert [int(cycle) for cycle, _, _ in frames] == [
        1, 3, 5
    ]

    assert all(
        int(size) == 12582912
        for _, _, size in frames
    )

    cleanup_pids = dict(cleanups)

    for index, (_, pid) in enumerate(rejections):
        assert pid == cleanup_pids[str(index * 2)]

    for cycle, pid, _ in frames:
        assert pid == cleanup_pids[cycle]

    recoveries = re.findall(
        r"^ADVERSARIAL_RECOVERY_OK cycle=(\d+)$",
        output,
        re.MULTILINE,
    )

    assert recoveries == ["1", "3", "5"]

    inspections = re.findall(
        r"^FAIL_CLOSED_INSPECTION_OK pid=(\d+)$",
        output,
        re.MULTILINE,
    )

    assert inspections == [
        pid for _, pid in cleanups
    ]

    for cycle, pid in cleanups:
        cleanup = output.index(
            f"ADVERSARIAL_CLEANUP_OK cycle={cycle} pid={pid}"
        )

        inspection = output.index(
            f"FAIL_CLOSED_INSPECTION_OK pid={pid}"
        )

        assert inspection < cleanup

        if int(cycle) % 2 == 0:
            case = rejections[int(cycle) // 2][0]

            rejection = output.index(
                f"ADVERSARIAL_REJECTION_OK case={case} pid={pid}"
            )

            assert inspection < rejection < cleanup

        else:
            frame = output.index(
                f"PROCESS_FRAME_OK cycle={cycle} "
                f"producer_pid={pid}"
            )

            recovery = output.index(
                f"ADVERSARIAL_RECOVERY_OK cycle={cycle}"
            )

            assert inspection < frame < cleanup < recovery

    assert "SECURITY_FAILURE" not in output
    assert "panicked at" not in output

    print("ALL_6_SANDBOX_INSPECTIONS_VERIFIED")
    print("WRONG_PID_REJECTION_VERIFIED")
    print("WRONG_UID_REJECTION_VERIFIED")
    print("WRONG_GID_REJECTION_VERIFIED")
    print("ALL_6_CHILD_CLEANUPS_VERIFIED")
    print("ALL_3_RECOVERIES_VERIFIED")
    print("ALL_9437184_PIXELS_VERIFIED")
    print("ADVERSARIAL_NO_DESCRIPTOR_LEAKS_VERIFIED")
    print("ADVERSARIAL_NO_ORPHANS_VERIFIED")


base.verify()

try:
    image = prepare()
    boot(image)
finally:
    base.verify()

    for path in PINS:
        verified_binary(path)

print("PHASE39D1D5C4E4C4E2_VALIDATION_PASS")
