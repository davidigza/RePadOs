#!/usr/bin/env python3

import gzip
import hashlib
import importlib.util
import json
import os
import pathlib
import subprocess
import time

os.umask(0o077)

ROOT = pathlib.Path.home() / "Documents/RePadOS"
REPO = ROOT / "upstream/ipad-nixos"
PUB = REPO / "artifacts/live/gcroot-repados-touch"

SRC = REPO / "artifacts/live/private/repados-touch-ramonly-20261227-190443"

DTB = ROOT / "build/touch-isolated/t7001-j81.dtb"

OUT = REPO / "artifacts/live/private" / (
    "repados-touch-isolated-" +
    time.strftime("%Y%m%d-%H%M%S")
)

def sha(data):
    return hashlib.sha256(data).hexdigest()

def require(condition, message):
    if not condition:
        raise SystemExit("ERROR: " + message)

print("===== FASE 29I: ISOLATED PAYLOAD =====")

spec = importlib.util.spec_from_file_location(
    "assembler",
    REPO / "boot/assemble_private_wifi_payload.py"
)

a = importlib.util.module_from_spec(spec)
spec.loader.exec_module(a)

names, parts = a.read_parts(PUB)

manifest = json.loads(
    (SRC / "REPADOS_MANIFEST.json").read_text()
)

source_blob = (SRC / "m1n1-linux.bin").read_bytes()
source_initramfs = (SRC / "initramfs.gz").read_bytes()

require(
    sha(source_blob) == manifest["payload_sha256"],
    "Payload de origen incorrecto"
)

source_parts = dict(parts)
source_parts["initramfs.gz"] = source_initramfs

require(
    source_blob == b"".join(
        source_parts[n] for n in names
    ),
    "Concatenacion original incorrecta"
)

print("SOURCE_PAYLOAD_OK")

dtb = DTB.read_bytes()

require(
    sha(dtb) ==
    "4f06908c9a575d202c9e432e5873197f06728b93b6eb4f7ce7f692fe72a5b7c8",
    "Device Tree no coincide con fase 29H"
)

def fdtget(path, prop):
    return subprocess.check_output(
        ["fdtget", "-t", "s", str(DTB), path, prop],
        text=True
    ).strip()

require(
    fdtget("/soc/pcie@610000000", "status") == "disabled",
    "PCIe no esta desactivado"
)

touch = fdtget("/aliases", "touchscreen0")

require(
    fdtget(touch, "firmware-name") ==
    "apple/j81-fwstart.z2fw",
    "Firmware tactil incorrecto"
)

print("ISOLATED_DTB_OK")

raw = gzip.decompress(source_initramfs)
entries = a.cpio_entries(raw)

init = entries["init"][1].decode()

require(
    init.count(" ext4 ") == 1,
    "No se identifica la solicitud de EXT4"
)

init = init.replace(" ext4 ", " ", 1)

subprocess.run(
    ["/bin/sh", "-n"],
    input=init,
    text=True,
    check=True
)

print("INIT_SYNTAX_OK")

overlay = a.newc_entry(
    "init", 0o100755, init.encode()
)

overlay += a.newc_entry("TRAILER!!!", 0)

new_initramfs = gzip.compress(
    raw + overlay,
    mtime=0
)

final_entries = a.cpio_entries(
    gzip.decompress(new_initramfs)
)

require(
    set(final_entries) == set(entries),
    "Inventario initramfs modificado"
)

for name, entry in entries.items():
    expected = init.encode() if name == "init" else entry[1]

    require(
        final_entries[name][1] == expected,
        "Contenido inesperado: " + name
    )

    require(
        final_entries[name][0] == entry[0],
        "Permisos inesperados: " + name
    )

print("INITRAMFS_VERIFIED")

fw_path, fw_hash, fw_size = a.TOUCH_FIRMWARE

firmware = final_entries[fw_path][1]

require(len(firmware) == fw_size, "Tamano Z2FW")
require(sha(firmware) == fw_hash, "Hash Z2FW")

print("TOUCH_FIRMWARE_OK")

bootargs = parts["bootargs"]

require(
    bootargs.startswith(b"chosen.bootargs="),
    "Formato bootargs inesperado"
)

require(
    b"efi=noruntime" not in bootargs,
    "Parametro EFI duplicado"
)

# Conserva exactamente los terminadores originales.
body = bootargs.rstrip(b"\x00\r\n")
suffix = bootargs[len(body):]

new_bootargs = body + b" efi=noruntime" + suffix

final_parts = dict(parts)

final_parts["t7001-j81.dtb"] = dtb
final_parts["initramfs.gz"] = new_initramfs
final_parts["bootargs"] = new_bootargs

blob = b"".join(
    final_parts[n] for n in names
)

OUT = a.private_out_dir(OUT)
OUT.mkdir(parents=True, exist_ok=False)
os.chmod(OUT, 0o700)

for name, data in final_parts.items():
    a.write_private(OUT / name, data)

a.write_private(OUT / "m1n1-linux.bin", blob)
a.write_private(OUT / "init.audit.sh", init.encode())

result = {
    "project": "RePadOS",
    "profile": "touch-isolated",
    "status": "NOT_APPROVED_FOR_DEVICE_BOOT",
    "source_sha256": sha(source_blob),
    "payload_sha256": sha(blob),
    "payload_size": len(blob),
    "dtb_sha256": sha(dtb),
    "firmware_sha256": sha(firmware),
    "kernel_sha256": sha(parts["Image.gz"]),
    "m1n1_sha256": sha(parts["m1n1.bin"]),
    "pcie_disabled_in_static_dtb": True,
    "efi_noruntime_requested": True,
    "ext4_load_request_removed": True,
    "physical_device_tested": False
}

a.write_private(
    OUT / "REPADOS_MANIFEST.json",
    (json.dumps(result, indent=2) + "\n").encode()
)

require(
    (OUT / "m1n1-linux.bin").read_bytes() == blob,
    "Verificacion final incorrecta"
)

print("===== INIT FINAL =====")
print(init)

print("===== BOOTARGS =====")
print(repr(new_bootargs))

print("===== MANIFEST =====")
print(json.dumps(result, indent=2))

print("OUTPUT:", OUT)
print("ISOLATED_PAYLOAD_OK")
print("NO_DEVICE_COMMANDS_EXECUTED")
print("===== FASE 29I COMPLETADA =====")
