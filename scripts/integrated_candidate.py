#!/usr/bin/env python3

"""Offline assembly of RePadOS Integrated v0.1.5."""

import argparse
import gzip
import json
import os
import subprocess
import zlib
from pathlib import Path

import power_candidate as pc

OUT = Path(
    "/Volumes/Models/RePadOS/artifacts/"
    "repados-integrated-v015"
)

UI_PATH = "usr/bin/repados-ui"
SUP_PATH = "usr/bin/repados-supervisor"

UI_HASH = (
    "216b704334f18419ab62cb1f02caaab997"
    "329317702182be9a272a86bf27b7c9"
)

OBSERVE_HASH = (
    "cc8ae100a655756b5d80181d107918e515"
    "f81f84d4d672236c82d6568a100f30"
)

OLD_HOOK = (
    b'[ -x /usr/bin/touchdemo-screen ] && '
    b'/usr/bin/touchdemo-screen '
    b'>/var/log/touchdemo.log 2>&1 &'
)

NEW_HOOK = (
    b'[ -x /usr/bin/repados-supervisor ] && '
    b'/usr/bin/repados-supervisor '
    b'>/var/log/repados-bootstrap.log 2>&1 &'
)


def expected():

    print("VERIFYING PROTECTED REFERENCES")

    parts = pc.expected()
    pc.verify(pc.OUT, parts)

    pc.checked(pc.OUT / pc.BLOB, OBSERVE_HASH)

    parts.pop(pc.MANIFEST)

    print("REFERENCE_ARTIFACTS_OK")

    ui = pc.checked(
        pc.ROOT / "build/apps/repados-ui-0.1.5",
        UI_HASH
    )

    pc.arm64(ui)

    supervisor_path = (
        pc.ROOT /
        "system/repados-supervisor/repados-supervisor.sh"
    )

    supervisor = supervisor_path.read_bytes()

    subprocess.run(
        ["/bin/sh", "-n", str(supervisor_path)],
        check=True
    )

    pc.check(
        b"v0.1.1" in supervisor,
        "unexpected supervisor version"
    )

    raw = gzip.decompress(parts["initramfs.gz"])
    files = pc.unpack(raw)

    pc.check(UI_PATH not in files, "UI already exists")
    pc.check(SUP_PATH not in files, "supervisor exists")

    hook_mode, hook = files[pc.HOOK]

    pc.check(
        hook.count(OLD_HOOK) == 1,
        "unexpected touchdemo hook"
    )

    new_hook = hook.replace(OLD_HOOK, NEW_HOOK)

    pc.check(
        b"loop_forever" in new_hook,
        "recovery loop missing"
    )

    pc.check(
        b"telnetd" in new_hook,
        "USB recovery missing"
    )

    pc.check(
        b"apple_z2.ko" in new_hook,
        "touch driver missing"
    )

    extra = (
        pc.entry(UI_PATH, ui, 0o100755)
        + pc.entry(SUP_PATH, supervisor, 0o100755)
        + pc.entry(pc.HOOK, new_hook, hook_mode)
        + pc.entry("TRAILER!!!")
    )

    archive = raw + extra

    parts["initramfs.gz"] = gzip.compress(
        archive,
        compresslevel=9,
        mtime=0
    )

    decoder = zlib.decompressobj(31)

    pc.check(
        decoder.decompress(parts["initramfs.gz"]) == archive
        and decoder.eof
        and not decoder.unused_data,
        "invalid gzip boundary"
    )

    result = pc.unpack(
        gzip.decompress(parts["initramfs.gz"])
    )

    expected_files = {
        **files,
        UI_PATH: (0o100755, ui),
        SUP_PATH: (0o100755, supervisor),
        pc.HOOK: (hook_mode, new_hook)
    }

    pc.check(
        result == expected_files,
        "unexpected initramfs changes"
    )

    pc.check(
        result["init"] == files["init"],
        "init changed"
    )

    pc.check(
        result[pc.MODULE] == files[pc.MODULE],
        "D2207 changed"
    )

    pc.check(
        result["lib/modules/apple_z2.ko"]
        == files["lib/modules/apple_z2.ko"],
        "touch driver changed"
    )

    pc.check(
        not any(
            "nvme" in n.lower() and n.endswith(".ko")
            for n in result
        ),
        "unexpected storage module"
    )

    parts[pc.BLOB] = b"".join(
        parts[name] for name in pc.PARTS
    )

    pc.check(
        len(parts[pc.BLOB]) < 128 * 1024**2,
        "payload too large"
    )

    manifest = {
        "status": "NOT_APPROVED_FOR_DEVICE_BOOT",
        "profile": "J81-integrated-v015",
        "physical_device_tested": False,
        "runtime_supervisor_tested": False,
        "reference_sha256": pc.BASE_HASH,
        "observe_sha256": OBSERVE_HASH,
        "protected_touch_sha256": pc.TOUCH_HASH,
        "launcher_sha256": UI_HASH,
        "supervisor_sha256": pc.sha(supervisor),
        "service_sha256": pc.MANAGER_HASH,
        "module_sha256": pc.KO_HASH,
        "firmware_sha256": pc.FW_HASH,
        "added": [UI_PATH, SUP_PATH],
        "modified": [pc.HOOK],
        "writes_enabled": False,
        "pcie_disabled": True,
        "touchdemo_autostart": False,
        "supervisor_autostart": True,
        "sha256": {
            k: pc.sha(v)
            for k, v in parts.items()
        }
    }

    parts[pc.MANIFEST] = (
        json.dumps(manifest, indent=2, sort_keys=True)
        + "\n"
    ).encode()

    print("INITRAMFS_DELTA_OK")
    print("INIT_UNCHANGED")
    print("TOUCH_DRIVER_UNCHANGED")
    print("D2207_UNCHANGED")
    print("USB_RECOVERY_PRESERVED")

    return parts


def main():

    parser = argparse.ArgumentParser()

    parser.add_argument(
        "--assemble",
        action="store_true"
    )

    args = parser.parse_args()

    os.umask(0o077)

    parts = expected()

    if args.assemble:

        pc.check(
            os.path.ismount("/Volumes/Models"),
            "external disk unavailable"
        )

        OUT.mkdir(mode=0o700, exist_ok=False)

        for name, data in parts.items():
            with (OUT / name).open("xb") as f:
                f.write(data)

    pc.verify(OUT, parts)

    print("INTEGRATED_CANDIDATE_VERIFIED")
    print(OUT)

    print(parts[pc.MANIFEST].decode())

    print("NO_DEVICE_COMMANDS_EXECUTED")


if __name__ == "__main__":
    main()
