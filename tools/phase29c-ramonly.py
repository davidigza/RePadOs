#!/usr/bin/env python3

import gzip
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import time

os.umask(0o077)

ROOT = Path.home() / "Documents/RePadOS"
REPO = ROOT / "upstream/ipad-nixos"

PUB = REPO / "artifacts/live/gcroot-repados-touch"

SRC = REPO / "artifacts/live/private" / (
    "repados-touch-only-20261227-185637"
)

OUT = REPO / "artifacts/live/private" / (
    "repados-touch-ramonly-" +
    time.strftime("%Y%m%d-%H%M%S")
)

def sha(data):
    return hashlib.sha256(data).hexdigest()

def require(condition, message):
    if not condition:
        raise SystemExit("ERROR: " + message)

print("===== FASE 29C: RAM ONLY =====")

spec = importlib.util.spec_from_file_location(
    "assembler",
    REPO / "boot/assemble_private_wifi_payload.py"
)

a = importlib.util.module_from_spec(spec)
spec.loader.exec_module(a)

names, parts = a.read_parts(PUB)

print("===== VERIFICAR PAYLOAD TOUCH =====")

manifest = json.loads(
    (SRC / "REPADOS_MANIFEST.json").read_text()
)

source_blob = (SRC / "m1n1-linux.bin").read_bytes()
source_initramfs = (SRC / "initramfs.gz").read_bytes()

require(
    sha(source_blob) == manifest["final_payload_sha256"],
    "Hash del payload original incorrecto"
)

source_parts = dict(parts)
source_parts["initramfs.gz"] = source_initramfs

require(
    source_blob == b"".join(
        source_parts[n] for n in names
    ),
    "Concatenacion original incorrecta"
)

raw = gzip.decompress(source_initramfs)
entries = a.cpio_entries(raw)

print("SOURCE_PAYLOAD_OK")

print("===== CREAR INIT RAM ONLY =====")

init = entries["init"][1].decode()

require(
    init.count("\nmount_subpartitions\n") == 1,
    "No se identifica mount_subpartitions"
)

init = init.replace(
    "\nmount_subpartitions\n",
    "\n# RePadOS: partition probing disabled\n"
)

marker = "\n# Hooks\n"

require(
    init.count(marker) == 1,
    "No se identifica el bloque de hooks"
)

# Conserva la inicializacion basica anterior
# a los hooks, pero elimina el arranque normal
# de postmarketOS y sus operaciones de disco.

init = init.split(marker, 1)[0] + """

echo "RePadOS RAM-only experimental boot"

sh /etc/postmarketos-mkinitfs/hooks/20-debug-shell.sh

# Fail closed: never continue into disk probing.
echo "RePadOS: debug hook returned unexpectedly"

while true; do
    sleep 1
done
"""

for forbidden in (
    "mount_subpartitions\n",
    "mount_boot_partition\n",
    "resize_root_partition\n",
    "resize_root_filesystem\n",
    "mount_root_partition\n",
    "switch_root",
):
    require(
        forbidden not in init,
        "Operacion no permitida: " + forbidden
    )

print("RAM_ONLY_INIT_OK")

print("===== PROTEGER HOOK DE ARRANQUE =====")

hook_path = (
    "etc/postmarketos-mkinitfs/"
    "hooks/20-debug-shell.sh"
)

hook = entries[hook_path][1].decode()

disabled = (
    "/usr/bin/charging-policy",
    "/lib/modules/rfkill.ko",
    "/usr/bin/wifi-up",
    "/usr/bin/tablet-dashboard-screen",
)

filtered = []
removed = []

for line in hook.splitlines():
    if any(token in line for token in disabled):
        removed.append(line)
        filtered.append(
            "# RePadOS: automatic service disabled"
        )
    else:
        filtered.append(line)

require(
    len(removed) == 4,
    "Numero inesperado de servicios desactivados"
)

hook = "\n".join(filtered) + "\n"

for line in removed:
    print("DISABLED:", line)

require(
    "insmod /lib/modules/apple_z2.ko" in hook,
    "Carga del controlador tactil perdida"
)

require(
    "/usr/bin/touchdemo-screen" in hook,
    "Inicio de TouchDemo perdido"
)

require(
    "setup_usb_network" in hook,
    "Recuperacion USB perdida"
)

require(
    "loop_forever" in hook,
    "Bucle de seguridad perdido"
)

print("SAFE_BOOT_HOOK_OK")

print("===== CONSTRUIR OVERLAY =====")

changes = {
    "init": init.encode(),
    hook_path: hook.encode(),
}

overlay = b"".join(
    a.newc_entry(name, 0o100755, data)
    for name, data in changes.items()
)

overlay += a.newc_entry("TRAILER!!!", 0)

final_raw = raw + overlay
final_initramfs = gzip.compress(
    final_raw, mtime=0
)

final_entries = a.cpio_entries(
    gzip.decompress(final_initramfs)
)

require(
    set(final_entries) == set(entries),
    "Inventario de archivos modificado"
)

for name, original in entries.items():
    expected = changes.get(name, original[1])

    require(
        final_entries[name][1] == expected,
        "Contenido inesperado: " + name
    )

    if name not in changes:
        require(
            final_entries[name][0] == original[0],
            "Permisos modificados: " + name
        )

print("ONLY_EXPECTED_FILES_CHANGED")

fw_path, fw_hash, fw_size = a.TOUCH_FIRMWARE

firmware = final_entries[fw_path][1]

require(
    len(firmware) == fw_size,
    "Tamano de firmware incorrecto"
)

require(
    sha(firmware) == fw_hash,
    "Firmware tactil modificado"
)

require(
    "etc/wpa_supplicant.conf" not in final_entries,
    "Credenciales WiFi inesperadas"
)

print("TOUCH_FIRMWARE_OK")

print("===== ENSAMBLAR PAYLOAD PROTEGIDO =====")

final_parts = dict(parts)
final_parts["initramfs.gz"] = final_initramfs

blob = b"".join(
    final_parts[name] for name in names
)

OUT = a.private_out_dir(OUT)
OUT.mkdir(parents=True, exist_ok=False)
os.chmod(OUT, 0o700)

a.write_private(
    OUT / "m1n1-linux.bin", blob
)

a.write_private(
    OUT / "initramfs.gz", final_initramfs
)

a.write_private(
    OUT / "bootargs", parts["bootargs"]
)

a.write_private(
    OUT / "init.audit.sh", init.encode()
)

a.write_private(
    OUT / "debug-hook.audit.sh", hook.encode()
)

result = {
    "project": "RePadOS",
    "profile": "touch-ramonly",
    "status": "PENDING_FINAL_SAFETY_REVIEW",
    "source": str(SRC),
    "source_sha256": sha(source_blob),
    "payload_sha256": sha(blob),
    "payload_size": len(blob),
    "firmware_sha256": sha(firmware),
    "changed_files": list(changes),
    "charging_policy_autostart": False,
    "wifi_autostart": False,
    "dashboard_autostart": False,
    "partition_probe_in_init": False,
    "normal_root_boot": False,
    "usb_recovery_preserved": True,
    "touchdemo_preserved": True,
    "physical_device_tested": False,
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

print("===== HOOK FINAL =====")
print(hook)

print("===== DEVICEINFO =====")
print(final_entries["etc/deviceinfo"][1].decode())

print("===== MDEV CONFIGURATION =====")

for name, entry in sorted(final_entries.items()):
    if "mdev" in name.lower():
        print(name)
        if b"\x00" not in entry[1]:
            print(entry[1].decode(errors="replace"))

print("===== STORAGE RELATED ENTRIES =====")

for name in sorted(final_entries):
    if any(t in name.lower() for t in (
        "nvme", "mmc", "mtd", "parted",
        "resize", "fsck", "kpartx"
    )):
        print(name)

print("===== MANIFEST =====")
print(json.dumps(result, indent=2))

print("OUTPUT:", OUT)
print("RAM_ONLY_PAYLOAD_OK")
print("NO_DEVICE_COMMANDS_EXECUTED")
print("===== FASE 29C COMPLETADA =====")
