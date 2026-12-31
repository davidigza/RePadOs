"""Read-only RMC inventory and disposable Debian guest preflight. No phase promotion."""
import argparse
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
PINS = {
    "orchard": ("505f4f45dc71fb594dd62b1cb8287e405de40708", ["devices/j81/device.toml"]),
    "ipad-nixos": ("e34f8b6bfdbc302f010a7f41d10e7e77535613ef",
                   ["kernel/default.nix", "nixos/ipad-air2-floe.nix"]),
}


def capture(*args):
    return subprocess.run(args, check=True, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL, text=True, timeout=12,
                          env={**os.environ, "LC_ALL": "C"}).stdout


def source():
    import tomllib
    for repo, (pin, paths) in PINS.items():
        directory = ROOT / "upstream" / repo
        git = ["git", "-C", str(directory)]
        if capture(*git, "rev-parse", "HEAD").strip() != pin:
            raise ValueError(f"{repo} revision changed")
        for path in paths:
            if (directory / path).read_text() != capture(*git, "show", f"{pin}:{path}"):
                raise ValueError(f"{repo}/{path} differs from reviewed revision")
    orchard = ROOT / "upstream/orchard/devices/j81/device.toml"
    features = tomllib.loads(orchard.read_text())["features"]
    surface = (ROOT / "system/repados-surface/src/lib.rs").read_text()
    compositor = (ROOT / "system/repados-compositor/src/compositor.rs").read_text()
    ui = (ROOT / "shell/repados-ui/src/main.rs").read_text()
    for snippet, source_text in [
        ("BYTES_PER_PIXEL: usize = 4;", surface),
        ("MAX_SURFACE_BYTES: usize = 12 * 1024 * 1024;", surface),
        ("MAX_DIMENSION: u32 = 4096;", surface),
        ("MAX_DISPLAY_DIMENSION: u32 = 4096;", compositor),
        ("Framebuffer::open()", ui),
    ]:
        if snippet not in source_text:
            raise ValueError(f"review changed graphics assumptions: {snippet}")
    return {
        "scope": "reviewed_source_only",
        "upstream_claims": {k: features[k] for k in (
            "display", "touch", "gpu_desktop", "audio_output", "video_decode_hevc")},
        "rgba_native_bytes": 2048 * 1536 * 4,
        "surface_budget_bytes": 12 * 1024 * 1024,
        "ui_framebuffer_path_present": True,
    }


def session_checks(info, sinks):
    globals_seen = set(re.findall(r"^\s*interface:\s*'([^']+)'", info, re.M))
    checks = {name: name in globals_seen for name in
              ("wl_compositor", "wl_shm", "wl_seat", "wl_output", "xdg_wm_base")}
    shm = re.search(r"(?ms)^interface:\s*'wl_shm'.*?(?=^interface:|\Z)", info)
    checks["shm_xrgb8888"] = bool(shm and re.search(
        r"(?im)^\s*(?:format:[^\n]*\bXRGB8888\b|1\s*=\s*'XR24')", shm.group()))
    checks["audio_sink_candidate"] = any(
        item.get("name") and item["name"] != "auto_null"
        and item.get("properties", {}).get("device.class") != "abstract"
        for item in sinks)
    return checks


def guest():
    if platform.system() != "Linux" or platform.machine() != "aarch64" or os.getuid() == 0:
        raise ValueError("use a non-root session in the disposable ARM64 Linux VM")
    if not os.getenv("WAYLAND_DISPLAY") or not os.getenv("XDG_RUNTIME_DIR"):
        raise ValueError("run inside the guest Wayland session")
    if os.getenv("PULSE_SERVER") or os.getenv("PULSE_SINK"):
        raise ValueError("use the guest default audio session without overrides")
    info = capture("/usr/bin/wayland-info")
    sinks = json.loads(capture("/usr/bin/pactl", "--format=json", "list", "sinks"))
    return {"scope": "guest_prerequisites_only", "checks": session_checks(info, sinks)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["source", "guest"])
    mode = parser.parse_args().mode
    try:
        result = source() if mode == "source" else guest()
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        # Never echo command output, display identifiers or audio device metadata.
        reason = str(error) if type(error) is ValueError else type(error).__name__
        print(json.dumps({"scope": mode, "blocked": reason}))
        return 2
    print(json.dumps(result, sort_keys=True))
    return 0 if all(result.get("checks", {}).values()) else 1


if __name__ == "__main__":
    sys.exit(main())
