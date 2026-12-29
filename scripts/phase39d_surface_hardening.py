import gzip
import hashlib
import json
import os
import subprocess as sp
from pathlib import Path

import phase39c_integrated as base

ROOT = base.ROOT
os.chdir(ROOT)

OUT = ROOT / "build/phase39d-hardening-guest"
OUT.mkdir(parents=True, exist_ok=True)

EXPECTED = '6e58c4d9edc1ef631be2334526c0d736b688b34e4c27280b5cbfed4a78322a7a'

TESTS = [
    "tests::retina_dimensions",
    "linux::tests::creates_sealed_surface",
    "linux::tests::rejects_wrong_size",
    "linux::tests::rejects_transparent_pixels",
    "linux::tests::denies_mutation",
    "linux::tests::denies_resize",
    "linux::tests::retina_surface",
    "linux::tests::surface_has_exec_seal",
    "linux::tests::surface_has_no_execute_permissions",
    "linux::tests::cannot_add_execute_permissions",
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
    "adversarial::rejects_multiple_descriptors_without_leaks",
    "adversarial::rejects_truncated_control_without_leaks",
    "adversarial::rejects_wrong_tag_with_descriptor",
    "adversarial::rejects_truncated_payload_with_descriptor",
    "adversarial::rejects_sealed_transparent_pixels",
    "adversarial::rejects_directory_descriptor",
    "adversarial::handles_backpressure_and_recovers",
    "adversarial::rejects_one_thousand_packets_without_leaks",
]

def prepare():
    artifacts = Path(
        "logs/phase39d-hardening-validation-artifacts.jsonl"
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
        "scripts/phase39d/init_surface_hardening.c",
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

    path = OUT / "surface-hardening.gz"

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

    output = output.replace("\r\n", "\n").replace("\r", "\n")

    print(output, flush=True)

    result.check_returncode()

    markers = [
        "SURFACE_LINUX_GUEST_READY",
        "SURFACE_LINUX_TESTS_OK",
        "SURFACE_NO_ORPHANS",
        "PHASE39D1D5C2_GUEST_PASS",
    ]

    for marker in markers:
        assert marker in output.splitlines(), marker

    for test in TESTS:
        if test == (
            "adversarial::"
            "rejects_one_thousand_packets_without_leaks"
        ):
            assert (
                f"test {test} ... "
                "ADVERSARIAL_1000_PACKETS_OK\nok"
            ) in output, test
        else:
            assert f"test {test} ... ok" in output, test

    assert "31 passed; 0 failed" in output

    assert "ADVERSARIAL_1000_PACKETS_OK" in output

    print("ALL_THIRTY_ONE_LINUX_TESTS_VERIFIED")
    print("ADVERSARIAL_NO_DESCRIPTOR_LEAKS")
    print("ADVERSARIAL_BACKPRESSURE_OK")

if __name__ == "__main__":
    base.verify()

    try:
        image = prepare()
        boot(image)
    finally:
        base.verify()

    print("PHASE39D1D5C2_PASS")
    print("NO_DEVICE_COMMANDS_EXECUTED")
