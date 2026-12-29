"""Private offline assembly. Never invokes a boot utility, VM or device."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import struct
import zlib
import subprocess

ROOT = Path(__file__).resolve().parents[1]
LIVE = ROOT / "upstream/ipad-nixos/artifacts/live"
PRIVATE = LIVE / "private"
BASE = PRIVATE / "repados-power-readonly-20261228-094712"
TOUCH = PRIVATE / "repados-touch-isolated-20261227-194301"
BASE_HASH = "0ee971f78f573d27ae00a52689550ca674eb0d4aba308db1b3f78d14f3e0f44b"
TOUCH_HASH = "1a78c2033667378a20871c4235994e30b32f2ec0b4554f25c87e66224aa606a0"
KO_HASH = "023eeea85424d3dd6055ca89bc1356ea4344659263aa7f0cce17fe30ae37abdd"
FW_HASH = "b9b4a072e9498bfac4e6dbb124fa5a758719ad0edfaf052855c955285369afaf"
MANAGER_HASH = "0cea03d76ddba68b5f9c99345ae28597036a545557f70163fd3f288b3da2d0a7"
LAUNCHER_HASH = "67db3c3e958fb14af1d2cb81105821a831d10e4d5337af2fc871d19180ba771f"
PARTS = ("m1n1.bin","bootargs","t7001-j81.dtb","Image.gz","initramfs.gz")
BLOB = "m1n1-linux.bin"
MANIFEST = "REPADOS_MANIFEST.json"
TARGET = "usr/bin/repados-power"
HOOK = "etc/postmarketos-mkinitfs/hooks/20-debug-shell.sh"
MODULE = "lib/modules/repados-d2207-readonly.ko"
OUT = Path("/Volumes/Models/RePadOS/artifacts/repados-power-observe-v1")


def check(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def checked(path, expected):
    data = path.read_bytes()
    check(sha(data) == expected, f"hash mismatch for {path.name}")
    return data


def arm64(data, module=False):
    check(data[:6] == b"\x7fELF\x02\x01" and len(data) >= 64, "ELF64 LSB required")
    kind, machine = struct.unpack_from("<HH", data, 16)
    check(machine == 183 and kind == (1 if module else 2), "unexpected AArch64 ELF type")
    if module:
        check(b"vermagic=7.3.0-rc1 SMP preempt mod_unload aarch64\0" in data, "module ABI")
    else:
        offset = struct.unpack_from("<Q",data,32)[0]
        size,count = struct.unpack_from("<HH",data,54)
        check(size == 56 and count and offset+count*size<=len(data), "ELF header")
        types = {struct.unpack_from("<I",data,offset+i*size)[0] for i in range(count)}
        check(1 in types and 3 not in types and 2 not in types, "static executable required")


def unpack(raw):
    """Walk every concatenated newc archive. Last overlay wins. Never extract paths."""
    i, files, trailer = 0, {}, False
    while i < len(raw):
        if raw[i] == 0:
            i += 1
            continue
        check(i%4 == 0 and raw[i:i+6] == b"070701", "invalid cpio header")
        fields = [int(raw[j:j+8],16) for j in range(i+6,i+110,8)]
        mode,size,length = fields[1],fields[6],fields[11]
        start=i+110
        check(length>1 and raw[start+length-1:start+length]==b"\0","bad cpio name")
        name=raw[start:start+length-1].decode()
        check(not name.startswith("/") and ".." not in name.split("/") and "\0" not in name,"unsafe path")
        start=(start+length+3)&~3
        i=(start+size+3)&~3
        check(i<=len(raw),"truncated cpio")
        trailer=name=="TRAILER!!!"
        if not trailer:
            files[str(Path(name))]=(mode,raw[start:start+size])
    check(trailer,"missing cpio trailer")
    return files


def entry(name, data=b"", mode=0):
    name=name.encode()+b"\0"
    header=b"070701"+b"".join(f"{n:08X}".encode() for n in
        (0,mode,0,0,1,0,len(data),0,0,0,0,len(name),0))
    def padded(b):
        return b+b"\0"*(-len(b)%4)
    return padded(header+name)+padded(data)


def expected():
    checked(TOUCH/BLOB,TOUCH_HASH)
    original=checked(BASE/BLOB,BASE_HASH)
    parts={name:(BASE/name).read_bytes() for name in PARTS}
    check(b"".join(parts.values())==original,"reference partitioning")
    check(b"efi=noruntime" in parts["bootargs"] and b"rdinit=/init" in parts["bootargs"],"bootargs")
    dt=BASE/PARTS[2]
    def prop(node,key):
        return subprocess.check_output(["fdtget","-t","s",dt,node,key],text=True).strip()
    check(prop("/soc/pcie@610000000","status")=="disabled","PCIe unexpectedly enabled")
    check(prop("/soc/i2c@20a110000/pmic@3c/charger","compatible")=="apple,j81-d2207-charger","charger")
    ts=prop("/aliases","touchscreen0")
    check(prop(ts,"compatible")=="apple,j81-touchscreen" and prop(ts,"firmware-name")=="apple/j81-fwstart.z2fw","touch")
    raw=gzip.decompress(parts["initramfs.gz"])
    files=unpack(raw)
    check(sha(files["lib/firmware/apple/j81-fwstart.z2fw"][1])==FW_HASH,"touch firmware")
    ko=checked(LIVE/"gcroot-repados-d2207/j81_d2207_charger.ko",KO_HASH)
    check(files[MODULE][1]==ko,"D2207 mismatch")
    arm64(ko,True)
    arm64(files["lib/modules/apple_z2.ko"][1],True)
    check(not any("nvme" in n.lower() and n.endswith(".ko") for n in files),"NVMe")
    init,hook=files["init"][1],files[HOOK][1]
    check(b"partition probing disabled" in init and HOOK.encode() in init and b"while true" in init,"init")
    check(all(k in hook for k in (b"setup_usb_network",b"TELNET_PORT=23",b"telnetd",b"apple_z2.ko",b"loop_forever")),"recovery")
    check(not any(k in init+hook for k in (b"charging-policy",b"d2207",b"repados-power",b"switch_root")),"unexpected startup")
    check(all(files[d][0]&0o170000==0o040000 for d in ("usr","usr/bin")),"target directory")
    check(TARGET not in files,"would replace file")
    app=checked(ROOT/"build/apps/repados-power-0.1.0",MANAGER_HASH)
    checked(ROOT/"build/apps/repados-ui-0.1.4",LAUNCHER_HASH)
    arm64(app)
    # m1n1 decodes gzip before handing a cpio to Linux. Use a single member.
    extra=entry(TARGET,app,0o100755)+entry("TRAILER!!!")
    parts["initramfs.gz"]=gzip.compress(raw+extra,compresslevel=9,mtime=0)
    decoder=zlib.decompressobj(31)
    check(decoder.decompress(parts["initramfs.gz"])==raw+extra and decoder.eof and not decoder.unused_data,"gzip boundary")
    check(unpack(gzip.decompress(parts["initramfs.gz"]))=={**files,TARGET:(0o100755,app)},"unexpected archive delta")
    parts[BLOB]=b"".join(parts.values())
    check(parts[BLOB].startswith(original[:-len((BASE/"initramfs.gz").read_bytes())]) and len(parts[BLOB])<128*1024**2,"payload size/order")
    manifest=dict(status="NOT_APPROVED_FOR_DEVICE_BOOT",profile="J81-observe-v1",physical_device_tested=False,
        reference_sha256=BASE_HASH,protected_touch_sha256=TOUCH_HASH,module_sha256=KO_HASH,
        service_sha256=MANAGER_HASH,firmware_sha256=FW_HASH,added=[TARGET],autoload=False,
        writes_enabled=False,pcie_disabled=True,sha256={k:sha(v) for k,v in parts.items()})
    parts[MANIFEST]=(json.dumps(manifest,indent=2,sort_keys=True)+"\n").encode()
    return parts


def verify(out,parts):
    check(not out.is_symlink() and not out.stat().st_mode&0o077,"private directory required")
    check({f.name for f in out.iterdir()}==set(parts),"unexpected inventory")
    for name,data in parts.items():
        p=out/name
        check(not p.is_symlink() and not p.stat().st_mode&0o077 and p.read_bytes()==data,f"mismatch {name}")


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--assemble",action="store_true")
    args=parser.parse_args()
    os.umask(0o077)
    parts=expected()
    if args.assemble:
        check(os.path.ismount("/Volumes/Models"),"external disk unavailable")
        OUT.mkdir(mode=0o700,exist_ok=False)
        for name,data in parts.items():
            with (OUT/name).open("xb") as f:
                f.write(data)
    verify(OUT,parts)
    print(OUT)
    print(parts[MANIFEST].decode())


if __name__=="__main__":
    main()
