import gzip
import hashlib
import json
import os
import subprocess as sp
from pathlib import Path

import phase39c_integrated as base

ROOT = base.ROOT
os.chdir(ROOT)

OUT = ROOT / "build/phase39d-receiver-guest"
OUT.mkdir(parents=True, exist_ok=True)

EXPECTED = (
    "0861dc409d25293eeea91a5996742599"
    "fef52c2d85b9b9228c148978d0ffeea5"
)

TESTS = [
    "tests::retina_dimensions",
    "linux::tests::creates_sealed_surface",
    "linux::tests::rejects_wrong_size",
    "linux::tests::rejects_transparent_pixels",
    "linux::tests::denies_mutation",
    "linux::tests::denies_resize",
    "linux::tests::retina_surface",
    "transport::tests::descriptor_roundtrip",
    "transport::tests::transferred_surface_remains_sealed",
    "transport::tests::disconnected_receiver_is_handled",
    "transport::tests::full_retina_descriptor_transfer",
    "receiver::tests::receives_valid_surface",
    "receiver::tests::rejects_missing_descriptor",
    "receiver::tests::rejects_wrong_tag",
    "receiver::tests::rejects_truncated_payload",
    "receiver::tests::handles_empty_socket",
    "receiver::tests::handles_disconnection",
    "receiver::tests::rejects_unsealed_descriptor",
    "receiver::tests::rejects_wrong_surface_size",
    "receiver::tests::receives_full_retina_surface",
]

def prepare():
    artifacts = Path(
        "logs/phase39d-receiver-artifacts.jsonl"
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

    print("SURFACE_TEST_BINARY_PIN_OK", digest)

    init = OUT / "init"

    sp.run([
        "zig", "cc",
        "-target", "aarch64-linux-musl",
        "-static", "-Os",
        "-Wall", "-Werror",
        "scripts/phase39d/init_surface_receiver.c",
        "-o", str(init),
    ], check=True)

    base.pc.arm64(init.read_bytes())

    chunks = [
        base.pc.entry("proc", b"", 0o040755),
        base.pc.entry(
            "init", init.read_bytes(), 0o100755
        ),
        base.pc.entry(
            "surface-tests", binary, 0o100755
        ),
        base.pc.entry("TRAILER!!!"),
    ]

    raw = b"".join(chunks)

    base.pc.unpack(raw)

    image = gzip.compress(
        raw, compresslevel=2, mtime=0
    )

    path = OUT / "surface-receiver.gz"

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

    print(output, flush=True)

    result.check_returncode()

    markers = [
        "SURFACE_LINUX_GUEST_READY",
        "SURFACE_LINUX_TESTS_OK",
        "SURFACE_NO_ORPHANS",
        "PHASE39D1D5B4_GUEST_PASS",
    ]

    for marker in markers:
        assert marker in output.splitlines(), marker

    for test in TESTS:
        assert f"test {test} ... ok" in output, test

    assert "20 passed; 0 failed" in output

    print("ALL_TWENTY_LINUX_TESTS_VERIFIED")

if __name__ == "__main__":
    base.verify()

    try:
        image = prepare()
        boot(image)
    finally:
        base.verify()

    print("PHASE39D1D5B4_PASS")
    print("NO_DEVICE_COMMANDS_EXECUTED")
