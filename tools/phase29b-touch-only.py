#!/usr/bin/env python3

import gzip
import hashlib
import importlib.util
import json
import os
import pathlib
import sys
import time

os.umask(0o077)

ROOT = pathlib.Path.home() / "Documents/RePadOS"
REPO = ROOT / "upstream/ipad-nixos"
PUB = REPO / "artifacts/live/gcroot-repados-touch"
FW = ROOT / "build/private-j81/touch/j81-fwstart.z2fw"

OUT = REPO / "artifacts/live/private" / (
    "repados-touch-only-" + time.strftime("%Y%m%d-%H%M%S")
)

def sha(data):
    return hashlib.sha256(data).hexdigest()

def require(condition, message):
    if not condition:
        raise SystemExit("ERROR: " + message)

print("===== FASE 29B =====")

print("===== CARGAR FUNCIONES ORCHARD =====")

spec = importlib.util.spec_from_file_location(
    "orchard_assembler",
    REPO / "boot/assemble_private_wifi_payload.py"
)

assembler = importlib.util.module_from_spec(spec)
spec.loader.exec_module(assembler)

print("===== VERIFICAR PAYLOAD PUBLICO =====")

names, parts = assembler.read_parts(PUB)

raw = gzip.decompress(parts["initramfs.gz"])
entries = assembler.cpio_entries(raw)

print("Initramfs descomprimido:", len(raw))
print("Entradas:", len(entries))

print("===== COMPONENTES MULTITACTILES =====")

required = [
    "lib/modules/apple_z2.ko",
    "usr/bin/touchdemo",
    "usr/bin/touchdemo-screen",
    "etc/deviceinfo",
]

for name in required:
    require(name in entries, "Falta " + name)
    require(bool(entries[name][1]), "Vacio: " + name)
    print("OK:", name, len(entries[name][1]), "bytes")

require(
    b"ecm.usb0" in entries["etc/deviceinfo"][1],
    "No se confirma USB ECM"
)

print("USB_RECOVERY_OK")

print("===== AUDITORIA DE SCRIPTS =====")

for name, entry in sorted(entries.items()):
    data = entry[1]

    selected = (
        name in ("init", "init_functions.sh")
        or "/hooks/" in name
        or name.endswith("charging-policy")
        or name.endswith("touchdemo-screen")
        or name.endswith("wifi-up")
    )

    if selected and data and b"\x00" not in data:
        print("\n---", name, "---")
        print(data.decode("utf-8", errors="replace"))

print("===== VERIFICAR FIRMWARE Z2FW =====")

firmware = FW.read_bytes()

fw_path, expected_sha, expected_size = (
    assembler.TOUCH_FIRMWARE
)

require(len(firmware) == expected_size, "Tamano Z2FW")
require(sha(firmware) == expected_sha, "Hash Z2FW")
require(firmware[:4] == b"Z2FW", "Magic Z2FW")
require(fw_path not in entries, "Firmware ya presente")

print("TOUCH_FIRMWARE_OK")

print("===== CREAR OVERLAY TOUCH ONLY =====")

overlay = assembler.build_overlay(
    [],
    [(fw_path, 0o100644, firmware)]
)

final_raw = raw + overlay
final_initramfs = gzip.compress(final_raw, mtime=0)

final_entries = assembler.cpio_entries(
    gzip.decompress(final_initramfs)
)

require(
    fw_path in final_entries,
    "Firmware ausente del resultado"
)

require(
    final_entries[fw_path][1] == firmware,
    "Firmware final incorrecto"
)

for name, entry in entries.items():
    require(
        name in final_entries,
        "Entrada original perdida: " + name
    )
    require(
        final_entries[name][1] == entry[1],
        "Contenido original modificado: " + name
    )

require(
    "etc/wpa_supplicant.conf" not in final_entries,
    "Credenciales WiFi presentes"
)

added = sorted(set(final_entries) - set(entries))

print("Entradas nuevas:", added)

allowed = {
    "lib",
    "lib/firmware",
    "lib/firmware/brcm",
    "lib/firmware/apple",
    fw_path,
}

require(
    set(added).issubset(allowed),
    "Entradas adicionales inesperadas"
)

print("ORIGINAL_CONTENT_PRESERVED")

print("===== ENSAMBLAR PAYLOAD =====")

final_parts = dict(parts)
final_parts["initramfs.gz"] = final_initramfs

blob = b"".join(final_parts[name] for name in names)

OUT = assembler.private_out_dir(OUT)
OUT.mkdir(parents=True, exist_ok=False)
os.chmod(OUT, 0o700)

assembler.write_private(
    OUT / "m1n1-linux.bin", blob
)

assembler.write_private(
    OUT / "initramfs.gz", final_initramfs
)

assembler.write_private(
    OUT / "bootargs", parts["bootargs"]
)

manifest = {
    "project": "RePadOS",
    "profile": "touch-only",
    "status": "NOT_APPROVED_FOR_DEVICE_BOOT",
    "public_payload": str(PUB.resolve()),
    "firmware_sha256": sha(firmware),
    "firmware_size": len(firmware),
    "original_payload_sha256": sha(
        (PUB / "m1n1-linux.bin").read_bytes()
    ),
    "final_payload_sha256": sha(blob),
    "final_payload_size": len(blob),
    "original_entries": len(entries),
    "final_entries": len(final_entries),
    "added_entries": added,
    "wifi_credentials_added": False,
    "wifi_firmware_added": False,
    "bootargs_modified": False,
}

assembler.write_private(
    OUT / "REPADOS_MANIFEST.json",
    (json.dumps(manifest, indent=2) + "\n").encode()
)

print("===== VERIFICACION FINAL =====")

saved = (OUT / "m1n1-linux.bin").read_bytes()

require(saved == blob, "Payload final incorrecto")

require(
    (OUT / "m1n1-linux.bin").stat().st_mode & 0o777
    == 0o600,
    "Permisos incorrectos"
)

print(json.dumps(manifest, indent=2))
print("OUTPUT:", OUT)
print("TOUCH_ONLY_PAYLOAD_OK")
print("NO_DEVICE_COMMANDS_EXECUTED")
print("===== FASE 29B COMPLETADA =====")
