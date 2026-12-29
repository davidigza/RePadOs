#!/usr/bin/env python3

import gzip
import hashlib
import re
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

sys.path.insert(0, str(ROOT / "scripts"))

import power_candidate as pc
import integrated_candidate as ic
import hardened_candidate as hc

EXPECTED_R2 = (
    "45818db81117c8382fa96f2f859af4516"
    "135da2dd658c4c17b14b7be98932e34"
)

parts = hc.expected()
pc.verify(hc.OUT, parts)

assert pc.sha(parts[pc.BLOB]) == EXPECTED_R2

r1 = pc.unpack(
    gzip.decompress(
        (ic.OUT / "initramfs.gz").read_bytes()
    )
)

r2 = pc.unpack(
    gzip.decompress(parts["initramfs.gz"])
)

supervisor = r2[ic.SUP_PATH][1]


class HardenedTests(unittest.TestCase):

    def test_exact_archive_delta(self):

        changed = {
            name for name in r2
            if r2[name] != r1.get(name)
        }

        self.assertEqual(set(r1), set(r2))

        self.assertEqual(changed, {
            "etc/deviceinfo",
            "init_functions.sh",
            "usr/bin/charging-policy",
            ic.SUP_PATH
        })

    def test_storage_functions_blocked(self):

        functions = r2["init_functions.sh"][1]

        blocked = [
            "mount_subpartitions",
            "find_root_partition",
            "find_boot_partition",
            "mount_boot_partition",
            "extract_initramfs_extra",
            "wait_root_partition",
            "resize_root_partition",
            "unlock_root_partition",
            "resize_root_filesystem",
            "mount_root_partition",
            "setup_bootchart2"
        ]

        for name in blocked:

            expected = (
                name.encode()
                + b"() {\n"
                + b'    echo "RePadOS: storage operation blocked" >&2\n'
                + b"    return 1\n}"
            )

            self.assertEqual(
                functions.count(expected), 1, name
            )

    def test_charging_policy_blocked(self):

        self.assertEqual(
            r2["usr/bin/charging-policy"][1],
            b'#!/bin/sh\n'
            b'echo "RePadOS: charging writes disabled" >&2\n'
            b'exit 1\n'
        )

    def test_deviceinfo_usb_preserved(self):

        def config(data):
            return dict(
                line.split(b"=", 1)
                for line in data.splitlines()
                if line.startswith(b"deviceinfo_")
                and b"=" in line
            )

        old = config(r1["etc/deviceinfo"][1])
        new = config(r2["etc/deviceinfo"][1])

        self.assertEqual(set(old), set(new))

        allowed = {
            b"deviceinfo_name",
            b"deviceinfo_manufacturer",
            b"deviceinfo_codename",
            b"deviceinfo_year",
            b"deviceinfo_screen_width",
            b"deviceinfo_screen_height",
            b"deviceinfo_chassis"
        }

        for key in old:
            if key not in allowed:
                self.assertEqual(
                    old[key], new[key], key
                )

        self.assertIn(
            b"Apple iPad Air 2",
            r2["etc/deviceinfo"][1]
        )

    def test_recovery_preserved(self):

        self.assertEqual(r1["init"], r2["init"])
        self.assertEqual(r1[pc.HOOK], r2[pc.HOOK])

        self.assertIn(
            b"partition probing disabled",
            r2["init"][1]
        )

    def test_supervisor_configuration(self):

        self.assertIn(b"v0.1.2", supervisor)
        self.assertIn(b'[ "$WAIT" -lt 60 ]', supervisor)
        self.assertIn(b"--dry-run --watch", supervisor)
        self.assertIn(b"MAX_ATTEMPTS=3", supervisor)

    def test_protected_boot_components(self):

        for name in pc.PARTS:

            if name == "initramfs.gz":
                continue

            self.assertEqual(
                parts[name],
                (ic.OUT / name).read_bytes(),
                name
            )


def supervisor_suite(tmp):

    source = supervisor.decode()

    # Replace only the two kernel-console writes.
    # Never execute them on the host.

    for path in [
        "/sys/module/printk/parameters/ignore_loglevel",
        "/proc/sys/kernel/printk"
    ]:

        pattern = (
            r"(?m)^[ \t]*echo [^\n]*>"
            + re.escape(path)
            + r"[^\n]*$"
        )

        source, count = re.subn(
            pattern,
            "    : # simulated kernel console control",
            source
        )

        assert count == 1, path

    assert "/proc/sys/kernel/printk" not in source
    assert "/sys/module/printk/parameters" not in source

    # Shorten only the simulated hardware wait.
    source = source.replace(
        '[ "$WAIT" -lt 60 ]',
        '[ "$WAIT" -lt 15 ]'
    )

    fixture = tmp / "supervisor-r2.sh"
    fixture.write_text(source)

    import test_supervisor as ts

    ts.SOURCE = fixture
    ts.EXPECTED_HASH = hashlib.sha256(
        fixture.read_bytes()
    ).hexdigest()

    return unittest.defaultTestLoader.loadTestsFromTestCase(
        ts.SupervisorTests
    )


if __name__ == "__main__":

    with tempfile.TemporaryDirectory(
        prefix="repados-r2-tests-"
    ) as directory:

        suite = unittest.TestSuite()

        suite.addTests(
            unittest.defaultTestLoader.loadTestsFromTestCase(
                HardenedTests
            )
        )

        suite.addTests(
            supervisor_suite(Path(directory))
        )

        result = unittest.TextTestRunner(
            verbosity=2
        ).run(suite)

        sys.exit(0 if result.wasSuccessful() else 1)
