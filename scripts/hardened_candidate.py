#!/usr/bin/env python3

"""RePadOS Integrated R2: offline RAM-only candidate."""

import argparse
import gzip
import json
import os
import re
import subprocess
import tempfile
import zlib

import power_candidate as pc
import integrated_candidate as ic

OUT = ic.OUT.parent / "repados-integrated-v015-r2"

R1_HASH = (
    "890ea31cad2ab89c58744b6c764e7a785"
    "ca39ac7801375df44156cfdb951ac8c"
)


def replace_once(data, old, new):

    pc.check(
        data.count(old) == 1,
        f"Unexpected source: {old!r}"
    )

    return data.replace(old, new, 1)


def shellcheck(data):

    with tempfile.NamedTemporaryFile() as f:
        f.write(data)
        f.flush()

        subprocess.run(
            ["/bin/sh", "-n", f.name],
            check=True
        )


def expected():

    parts = ic.expected()

    pc.verify(ic.OUT, parts)

    pc.check(
        pc.sha(parts[pc.BLOB]) == R1_HASH,
        "R1 hash mismatch"
    )

    parts.pop(pc.MANIFEST)

    raw = gzip.decompress(parts["initramfs.gz"])
    files = pc.unpack(raw)

    changes = {}

    def update(name, data):

        mode, old = files[name]

        pc.check(data != old, f"No change: {name}")

        changes[name] = (mode, data)

    # 1. Supervisor v0.1.2

    supervisor = files[ic.SUP_PATH][1]

    supervisor = supervisor.replace(
        b"v0.1.1",
        b"v0.1.2"
    )

    supervisor = replace_once(
        supervisor,
        b'[ "$WAIT" -lt 15 ]',
        b'[ "$WAIT" -lt 60 ]'
    )

    supervisor = replace_once(
        supervisor,
        b"start_ui() {\n",
        b"""start_ui() {

    # Keep kernel diagnostics in dmesg, not on the launcher.
    echo 0 >/sys/module/printk/parameters/ignore_loglevel 2>/dev/null || true
    echo "1 1 1 1" >/proc/sys/kernel/printk 2>/dev/null || true

"""
    )

    shellcheck(supervisor)

    update(ic.SUP_PATH, supervisor)

    # 2. Device identification.
    # Preserve the existing USB and boot configuration.

    name = "etc/deviceinfo"

    deviceinfo = files[name][1]

    for old, new in [
        (b'Sony Xperia Z5', b'Apple iPad Air 2'),
        (b'deviceinfo_manufacturer="Sony"',
         b'deviceinfo_manufacturer="Apple"'),
        (b'sony-sumire', b'apple-j81'),
        (b'deviceinfo_year="2015"',
         b'deviceinfo_year="2014"'),
        (b'deviceinfo_screen_width="1080"',
         b'deviceinfo_screen_width="1536"'),
        (b'deviceinfo_screen_height="1920"',
         b'deviceinfo_screen_height="2048"'),
        (b'deviceinfo_chassis="handset"',
         b'deviceinfo_chassis="tablet"')
    ]:
        deviceinfo = replace_once(
            deviceinfo, old, new
        )

    shellcheck(deviceinfo)

    update(name, deviceinfo)

    # 3. Neutralize the legacy charging policy.

    update(
        "usr/bin/charging-policy",
        b"""#!/bin/sh
echo "RePadOS: charging writes disabled" >&2
exit 1
"""
    )

    # 4. Disable inherited storage functions.
    # Keep the existing RAM-only initialization and USB functions.

    name = "init_functions.sh"

    functions = files[name][1]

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

    for function in blocked:

        pattern = (
            rb"(?m)^"
            + function.encode()
            + rb"\(\) \{\n[\s\S]*?^\}"
        )

        replacement = (
            function.encode()
            + b"() {\n"
            + b'    echo "RePadOS: storage operation blocked" >&2\n'
            + b"    return 1\n}"
        )

        functions, count = re.subn(
            pattern,
            lambda _: replacement,
            functions
        )

        pc.check(
            count == 1,
            f"Unexpected function: {function}"
        )

    shellcheck(functions)

    update(name, functions)

    # 5. Append a controlled CPIO overlay.
    # Preserve original metadata and protected binaries.

    overlay = b"".join(
        pc.entry(name, data, mode)
        for name, (mode, data) in changes.items()
    )

    overlay += pc.entry("TRAILER!!!")

    archive = raw + overlay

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
        "gzip boundary"
    )

    result = pc.unpack(
        gzip.decompress(parts["initramfs.gz"])
    )

    pc.check(
        result == {**files, **changes},
        "Unexpected archive changes"
    )

    protected = [
        "init",
        pc.HOOK,
        pc.MODULE,
        pc.TARGET,
        ic.UI_PATH,
        "lib/modules/apple_z2.ko",
        "lib/firmware/apple/j81-fwstart.z2fw",
        "bin/busybox",
        "bin/busybox-extras",
        "usr/sbin/msm-fb-refresher",
        "usr/sbin/telnetd"
    ]

    for name in protected:

        pc.check(
            result[name] == files[name],
            f"Protected file changed: {name}"
        )

        print("PRESERVED", name)

    parts[pc.BLOB] = b"".join(
        parts[name] for name in pc.PARTS
    )

    pc.check(
        len(parts[pc.BLOB]) < 128 * 1024**2,
        "Payload too large"
    )

    manifest = {
        "profile": "J81-integrated-v015-r2",
        "status": "NOT_APPROVED_FOR_DEVICE_BOOT",
        "parent_sha256": R1_HASH,
        "physical_device_tested": False,
        "runtime_supervisor_tested": False,
        "writes_enabled": False,
        "pcie_disabled": True,
        "supervisor_version": "0.1.2",
        "touch_wait_seconds": 60,
        "charging_policy_neutralized": True,
        "storage_functions_neutralized": blocked,
        "modified": sorted(changes),
        "sha256": {
            name: pc.sha(data)
            for name, data in parts.items()
        }
    }

    parts[pc.MANIFEST] = (
        json.dumps(manifest, indent=2, sort_keys=True)
        + "\n"
    ).encode()

    print("R2_ARCHIVE_DELTA_OK")
    print("R2_PROTECTED_COMPONENTS_OK")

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
            "External disk unavailable"
        )

        OUT.mkdir(mode=0o700, exist_ok=False)

        for name, data in parts.items():

            with (OUT / name).open("xb") as f:
                f.write(data)

    pc.verify(OUT, parts)

    print("R2_CANDIDATE_VERIFIED")
    print(OUT)
    print(parts[pc.MANIFEST].decode())
    print("NO_DEVICE_COMMANDS_EXECUTED")


if __name__ == "__main__":
    main()
