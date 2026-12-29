"""Offline inventory. Read the Mac registry only. Never open a USB interface."""
import json
import platform
import plistlib
import shutil
import subprocess
import sys


def read(*args):
    try:
        return subprocess.check_output(args, stderr=subprocess.DEVNULL, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return None


def value(*args):
    return (read(*args) or b"").decode(errors="replace").strip() or None


def usb(raw):
    try:
        roots = plistlib.loads(raw)
        if not isinstance(roots, list):
            raise ValueError
        devices = []
        # -r returns each matching service as a root. Ignore nested interfaces.
        for node in roots:
            if node.get("idVendor") != 0x05AC:
                continue
            pid = node["idProduct"]
            mode = {0x1227: "DFU", 0x1281: "recovery", 0x4141: "PongoOS"}.get(pid)
            devices.append(dict(pid=f"{pid:04x}", hint=mode or "other Apple",
                                ipad_label="ipad" in str(node.get("USB Product Name")).lower()))
        return dict(status="ok", apple=devices, identity_verified=False)
    except (ValueError, KeyError, TypeError, AttributeError, plistlib.InvalidFileException):
        return dict(status="unavailable")


def main():
    report = dict(os=platform.system(), arch=platform.machine(), python=sys.version.split()[0],
                  free_gib=shutil.disk_usage(".").free // 2**30)
    names = "git clang make rustc cargo node tsc code nix qemu-system-aarch64 qemu-system-x86_64 limactl docker dtc cpio gzip pkg-config lsusb"
    report["tools"] = {name: shutil.which(name) for name in names.split()}
    if report["os"] == "Darwin":
        report["macos"] = value("/usr/bin/sw_vers", "-productVersion")
        report["developer_dir"] = value("/usr/bin/xcode-select", "-p")
        for key in ("hw.model", "machdep.cpu.brand_string", "hw.memsize", "kern.hv_support"):
            report[key] = value("/usr/sbin/sysctl", "-n", key)
        report["usb"] = usb(read("/usr/sbin/ioreg", "-a", "-r", "-c", "IOUSBHostDevice"))
    else:
        report["usb"] = dict(status="unsupported")
    print(json.dumps(report, indent=2))
    return int(report["usb"]["status"] != "ok")


if __name__ == "__main__":
    sys.exit(main())
