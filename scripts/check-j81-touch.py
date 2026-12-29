"""Offline inspection only. Does not assemble, load or send a boot image."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--dtb", type=Path, default=root / "build/linux-v0.1/t7001-j81.dtb")
parser.add_argument("--firmware", type=Path)
args = parser.parse_args()
recipe = json.loads((root / "upstream/orchard/devices/j81/firmware.json").read_text())
fw = "apple/j81-fwstart.z2fw"
expected = next(item["sha256"] for item in recipe["outputs"]
                if item["destination"] == "lib/firmware/" + fw)
if recipe["device"] != "iPad5,3" or expected != "b9b4a072e9498bfac4e6dbb124fa5a758719ad0edfaf052855c955285369afaf":
    raise SystemExit("Unexpected firmware recipe")


def prop(node, key, default=""):
    return subprocess.check_output(["fdtget", "-t", "s", "-d", default,
                                    args.dtb, node, key], text=True).strip()


spi = "/soc/spi@20a08c000"
children = subprocess.check_output(["fdtget", "-l", args.dtb, spi], text=True).splitlines()
nodes = [spi + "/" + name for name in children]
matches = [node for node in nodes if "apple,j81-touchscreen" in prop(node, "compatible").split()
           and prop(node, "status", "okay") == "okay" and prop(node, "firmware-name") == fw]
dt_ok = (prop(spi, "status", "okay") == "okay" and len(matches) == 1
         and prop("/aliases", "touchscreen0") == matches[0])
fw_ok = args.firmware is not None and hashlib.sha256(args.firmware.read_bytes()).hexdigest() == expected
print("Enabled J81 touch node, firmware name and calibration alias:", dt_ok)
print("Private firmware SHA-256 verified:", fw_ok)
print("These checks do not verify driver, live calibration, power or boot safety.")
raise SystemExit(0 if dt_ok and fw_ok else 1)
