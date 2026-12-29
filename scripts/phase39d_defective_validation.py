from pathlib import Path
import gzip
import hashlib
import os
import re
import subprocess as sp

import phase39c_integrated as base

ROOT = base.ROOT

os.chdir(ROOT)

OUT = ROOT / "build/phase39d-defective-guest"

OUT.mkdir(parents=True, exist_ok=True)

TARGET = "aarch64-unknown-linux-musl/release/examples"

PINS = {
    "graphics-inspected-producer": (
        ROOT / "build/phase39d-live-inspection/cargo"
        / TARGET / "graphics_inspected_producer",
        "9c5010964b4e198b6cc3bd0c749a04329"
        "ca4059d7b5a505814907ccbe640997e",
    ),
    "graphics-defective-supervisor": (
        ROOT / "build/phase39d-defective-supervisor/cargo"
        / TARGET / "graphics_defective_supervisor",
        "7ffd91f127f8218113107176c3fdaee45"
        "af93cacdfd4dc998ecc13afc0d99c11",
    ),
    "graphics-defective-seccomp": (
        ROOT / "build/phase39d-defective-sandbox/cargo"
        / TARGET / "graphics_defective_seccomp",
        "8157e13b28f92ee56a5d469854b353f9d"
        "2556401b7ef8c51f53dffa01c19c325",
    ),
    "graphics-defective-descriptor": (
        ROOT / "build/phase39d-defective-sandbox/cargo"
        / TARGET / "graphics_defective_descriptor",
        "b272ca7abccfe2a2b8b33991f456a855"
        "61e90de153540ab55cbe82cd215bf9cf",
    ),
    "graphics-defective-limits": (
        ROOT / "build/phase39d-defective-sandbox/cargo"
        / TARGET / "graphics_defective_limits",
        "d1a39dd9b7237a80859904a169d3ef325"
        "a955c9a35a3af74b36c667ecb5d3aac",
    ),
}


def verified_binary(name):
    path, expected = PINS[name]

    data = path.read_bytes()

    base.pc.arm64(data)

    actual = hashlib.sha256(data).hexdigest()

    assert actual == expected, (
        name, actual, expected
    )

    print("BINARY_PIN_OK", name, actual)

    return data


def prepare():
    source = Path(
        "scripts/phase39d/init_fail_closed.c"
    ).read_text()

    assert source.count(
        '"/graphics-fail-closed-supervisor"'
    ) == 2

    source = source.replace(
        '"/graphics-fail-closed-supervisor"',
        '"/graphics-defective-supervisor"'
    )

    assert "PHASE39D1D5C4E4C4D2" in source

    source = source.replace(
        "PHASE39D1D5C4E4C4D2",
        "PHASE39D1D5C4E4C4E3C3"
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
    ]

    for name in PINS:
        entries.append((
            name,
            0o100755,
            verified_binary(name),
        ))

    entries.append(("TRAILER!!!", 0, b""))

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

    image = OUT / "defective-validation.gz"

    image.write_bytes(
        gzip.compress(
            bytes(archive),
            compresslevel=2,
            mtime=0,
        )
    )

    print("DEFECTIVE_INITRAMFS_READY", image)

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

    output = result.stdout.replace(
        "\r\n", "\n"
    ).replace("\r", "\n")

    print(output, flush=True)

    assert result.returncode == 0

    lines = output.splitlines()

    for marker in [
        "DEFECTIVE_SESSIONS_OK total=6",
        "DEFECTIVE_REJECTIONS_OK total=3",
        "DEFECTIVE_RECOVERIES_OK total=3",
        "DEFECTIVE_NO_DESCRIPTOR_LEAKS",
        "DEFECTIVE_NO_CHILDREN_LEFT",
        "DEFECTIVE_SUPERVISOR_PASS",
        "AUTHENTICATED_SUPERVISOR_EXIT_OK",
        "AUTHENTICATED_PARENT_IDENTITY_OK",
        "AUTHENTICATED_TRANSFER_NO_ORPHANS",
        "PHASE39D1D5C4E4C4E3C3_GUEST_PASS",
    ]:
        assert marker in lines, marker

    rejections = re.findall(
        r"^DEFECTIVE_REJECTION_OK "
        r"case=(\w+) pid=(\d+)$",
        output,
        re.MULTILINE,
    )

    assert [case for case, _ in rejections] == [
        "MISSING_SECCOMP",
        "EXTRA_DESCRIPTOR",
        "WRONG_LIMITS",
    ], rejections

    withheld = re.findall(
        r"^AUTHORIZATION_WITHHELD pid=(\d+)$",
        output,
        re.MULTILINE,
    )

    assert withheld == [
        pid for _, pid in rejections
    ]

    cleanups = re.findall(
        r"^DEFECTIVE_CLEANUP_OK "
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

    cleanup_pids = dict(cleanups)

    frames = re.findall(
        r"^PROCESS_FRAME_OK cycle=(\d+) "
        r"producer_pid=(\d+) bytes=(\d+)$",
        output,
        re.MULTILINE,
    )

    assert len(frames) == 3

    assert [cycle for cycle, _, _ in frames] == [
        "1", "3", "5"
    ]

    assert all(
        int(size) == 12582912
        for _, _, size in frames
    )

    for cycle, pid, _ in frames:
        assert pid == cleanup_pids[cycle]

    for index, (_, pid) in enumerate(rejections):
        assert pid == cleanup_pids[str(index * 2)]

    recoveries = re.findall(
        r"^DEFECTIVE_RECOVERY_OK cycle=(\d+)$",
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
        cleanup_pids[cycle]
        for cycle in ["1", "3", "5"]
    ]

    for index, (case, pid) in enumerate(rejections):
        rejection = output.index(
            f"DEFECTIVE_REJECTION_OK case={case} pid={pid}"
        )

        authorization = output.index(
            f"AUTHORIZATION_WITHHELD pid={pid}"
        )

        cleanup = output.index(
            f"DEFECTIVE_CLEANUP_OK cycle={index * 2} pid={pid}"
        )

        assert rejection < authorization < cleanup

    for cycle, pid, size in frames:
        inspection = output.index(
            f"FAIL_CLOSED_INSPECTION_OK pid={pid}"
        )

        frame = output.index(
            f"PROCESS_FRAME_OK cycle={cycle} "
            f"producer_pid={pid} bytes={size}"
        )

        cleanup = output.index(
            f"DEFECTIVE_CLEANUP_OK cycle={cycle} pid={pid}"
        )

        recovery = output.index(
            f"DEFECTIVE_RECOVERY_OK cycle={cycle}"
        )

        assert inspection < frame < cleanup < recovery

    assert lines.count(
        "INDEPENDENT_SANDBOX_AUTHORIZATION_OK"
    ) == 3

    for prefix in [
        "DEFECTIVE_SECCOMP_READY",
        "DEFECTIVE_DESCRIPTOR_READY",
        "DEFECTIVE_LIMITS_READY",
    ]:
        assert sum(
            line.startswith(prefix)
            for line in lines
        ) == 1, prefix

    assert "SECURITY_FAILURE" not in output
    assert "panicked at" not in output

    print("MISSING_SECCOMP_REJECTION_VERIFIED")
    print("EXTRA_DESCRIPTOR_REJECTION_VERIFIED")
    print("WRONG_LIMITS_REJECTION_VERIFIED")
    print("ALL_3_AUTHORIZATIONS_WITHHELD")
    print("ALL_6_CHILD_CLEANUPS_VERIFIED")
    print("ALL_3_RECOVERIES_VERIFIED")
    print("ALL_9437184_PIXELS_VERIFIED")
    print("DEFECTIVE_NO_DESCRIPTOR_LEAKS_VERIFIED")
    print("DEFECTIVE_NO_ORPHANS_VERIFIED")


base.verify()

try:
    image = prepare()
    boot(image)
finally:
    base.verify()

    for name in PINS:
        verified_binary(name)

print("PHASE39D1D5C4E4C4E3C3_VALIDATION_PASS")
print("NO_DEVICE_COMMANDS_EXECUTED")
