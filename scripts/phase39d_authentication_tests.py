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

OUT = ROOT / "build/phase39d-authentication-guest"

OUT.mkdir(parents=True, exist_ok=True)

EXPECTED = (
    "767e2ac564edc10ba94a3102070a4a11"
    "f78ba90a1df87e1ffebd05a68274f1ba"
)

TESTS = [
    "accepts_correct_credentials",
    "rejects_wrong_pid",
    "rejects_wrong_uid",
    "rejects_wrong_gid",
    "rejects_missing_credentials",
    "handles_empty_authenticated_socket",
    "handles_authenticated_disconnect",
    "accepts_authenticated_retina_surface",
    "rejects_one_thousand_wrong_identities_without_leaks",
    "recovers_after_rejected_identity",
]


def prepare():
    records = [
        json.loads(line)
        for line in Path(
            "logs/phase39d-authentication-tests-artifacts.jsonl"
        ).read_text().splitlines()
    ]

    artifacts = [
        Path(item["executable"])
        for item in records
        if item.get("executable")
        and item.get("profile", {}).get("test")
    ]

    assert len(artifacts) == 1, artifacts

    data = artifacts[0].read_bytes()

    base.pc.arm64(data)

    actual = hashlib.sha256(data).hexdigest()

    assert actual == EXPECTED, actual

    print("AUTHENTICATION_ARTIFACT_VERIFIED", actual)

    init = OUT / "init"

    sp.run([
        "zig", "cc",
        "-target", "aarch64-linux-musl",
        "-static",
        "-Os",
        "-Wall",
        "-Werror",
        "scripts/phase39d/init_authentication.c",
        "-o", str(init),
    ], check=True)

    raw = b"".join([
        base.pc.entry("proc", b"", 0o040755),
        base.pc.entry("init", init.read_bytes(), 0o100755),
        base.pc.entry("authentication-tests", data, 0o100755),
        base.pc.entry("TRAILER!!!"),
    ])

    base.pc.unpack(raw)

    image = OUT / "authentication.gz"

    image.write_bytes(
        gzip.compress(raw, compresslevel=2, mtime=0)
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

    print(output, flush=True)

    result.check_returncode()

    lines = output.splitlines()

    markers = [
        "AUTHENTICATION_GUEST_READY",
        "AUTHENTICATION_TESTS_OK",
        "AUTHENTICATION_NO_ORPHANS",
        "PHASE39D1D5C4E3B_GUEST_PASS",
    ]

    for marker in markers:
        assert marker in lines, marker

    assert "41 passed; 0 failed" in output

    for test in TESTS:
        pattern = (
            "test authentication_tests::"
            + re.escape(test)
            + r" [.][.][.] .*?ok"
        )

        assert re.search(
            pattern, output, re.DOTALL
        ), test

        print("AUTHENTICATION_TEST_VERIFIED", test)

    for marker in [
        "AUTHENTICATED_RETINA_OK",
        "AUTHENTICATION_1000_REJECTIONS_OK",
        "AUTHENTICATION_RECOVERY_OK",
        "ADVERSARIAL_1000_PACKETS_OK",
    ]:
        assert marker in output, marker

    print("ALL_41_LINUX_TESTS_VERIFIED")
    print("ALL_10_AUTHENTICATION_TESTS_VERIFIED")
    print("AUTHENTICATION_NO_DESCRIPTOR_LEAKS")
    print("AUTHENTICATION_RECOVERY_VERIFIED")


if __name__ == "__main__":
    base.verify()

    try:
        boot(prepare())
    finally:
        base.verify()

    print("PHASE39D1D5C4E3B_VALIDATION_PASS")
