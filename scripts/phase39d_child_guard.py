from pathlib import Path
import gzip
import hashlib
import json
import os
import re
import subprocess as sp

import phase39c_integrated as base

ROOT = base.ROOT

os.chdir(ROOT)

OUT = ROOT / "build/phase39d-child-guard-guest"

OUT.mkdir(parents=True, exist_ok=True)

EXPECTED = (
    "0d507765e903e5c78704009008eb7ec32"
    "b553c7e4b7635580e9fdb71eb3deee5"
)

TESTS = [
    "reaps_running_child",
    "cleanup_is_idempotent",
    "handles_already_exited_child",
    "drop_reaps_child",
    "panic_unwinding_reaps_child",
]

def prepare():
    candidates = []

    for line in Path(
        "logs/phase39d-child-guard-artifacts.jsonl"
    ).read_text().splitlines():

        item = json.loads(line)

        if (
            item.get("reason") == "compiler-artifact"
            and item.get("profile", {}).get("test")
            and item.get("executable")
        ):
            candidates.append(Path(item["executable"]))

    assert len(candidates) == 1, candidates

    binary = candidates[0]

    data = binary.read_bytes()

    base.pc.arm64(data)

    assert hashlib.sha256(data).hexdigest() == EXPECTED

    print("CHILD_GUARD_TEST_BINARY_PIN_OK", binary)

    init = OUT / "init"

    sleeper = OUT / "sleep"

    for source, destination in [
        ("scripts/phase39d/init_child_guard.c", init),
        ("scripts/phase39d/child_guard_sleep.c", sleeper),
    ]:
        sp.run([
            "zig", "cc",
            "-target", "aarch64-linux-musl",
            "-static",
            "-Os",
            "-Wall",
            "-Werror",
            source,
            "-o", str(destination),
        ], check=True)

        base.pc.arm64(destination.read_bytes())

    # Generate a standalone newc initramfs.
    # Avoid dependencies on previous archive helpers.

    entries = [
        ("proc", 0o040755, b""),
        ("dev", 0o040755, b""),
        ("bin", 0o040755, b""),
        ("init", 0o100755, init.read_bytes()),
        ("bin/sleep", 0o100755, sleeper.read_bytes()),
        ("child-guard-tests", 0o100755, data),
        ("TRAILER!!!", 0, b""),
    ]

    archive = bytearray()

    for inode, (name, mode, payload) in enumerate(entries, 1):

        filename = name.encode() + b"\0"

        fields = [
            inode, mode, 0, 0, 1, 0,
            len(payload),
            0, 0, 0, 0,
            len(filename), 0,
        ]

        archive.extend(
            b"070701"
            + "".join(f"{n:08x}" for n in fields).encode()
        )

        archive.extend(filename)

        archive.extend(b"\0" * (-len(archive) % 4))

        archive.extend(payload)

        archive.extend(b"\0" * (-len(archive) % 4))

    image = OUT / "child-guard.gz"

    image.write_bytes(
        gzip.compress(bytes(archive), compresslevel=2, mtime=0)
    )

    print("INITRAMFS_READY", image)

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

    result = sp.run(
        command,
        stdout=sp.PIPE,
        stderr=sp.STDOUT,
        timeout=120,
        text=True,
    )

    output = result.stdout

    print(output, flush=True)

    assert result.returncode == 0, result.returncode

    lines = output.splitlines()

    for marker in [
        "DEV_NULL_VERIFIED",
        "SLEEP_EXECUTABLE_VERIFIED",
        "CHILD_GUARD_GUEST_READY",
        "PANIC_UNWIND_CHILD_REAPED",
        "CHILD_GUARD_TESTS_OK",
        "CHILD_GUARD_NO_ORPHANS",
        "PHASE39D1D5C4E4C4C_GUEST_PASS",
    ]:
        assert marker in lines, marker

    assert "15 passed; 0 failed" in output

    for test in TESTS:
        pattern = (
            r"test child_guard::tests::"
            + re.escape(test)
            + r" \.\.\. .*?ok"
        )

        assert re.search(pattern, output, re.DOTALL), test

    print("ALL_15_SANDBOX_TESTS_VERIFIED")
    print("ALL_5_CHILD_GUARD_TESTS_VERIFIED")
    print("PANIC_CLEANUP_VERIFIED")
    print("IDEMPOTENT_CLEANUP_VERIFIED")
    print("NO_ORPHAN_PROCESSES_VERIFIED")


base.verify()

try:
    image = prepare()
    boot(image)
finally:
    base.verify()

print("PHASE39D1D5C4E4C4C_VALIDATION_PASS")
