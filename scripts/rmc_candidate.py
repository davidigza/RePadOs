"""Private offline J81 RAM-only diagnostic. No transport or hardware access."""
import argparse
import gzip
import json
import os

import alpha_candidate as alpha
import power_candidate as pc

BASE = alpha.BUILD / "repados-v020-alpha-r1"
UI = "usr/bin/repados-ui"
MANIFEST_HASH = "a0cf34be0f4a0457dc335eef1facff30b84e8024fc2d459a3c384d32f6bfe6b7"
BASE_HASH = "245ae61f7afa828f1672fa6edecb40a4e4486042936692cc59dd679af1ba1a84"


def candidate(revision):
    baseline = json.loads(pc.checked(BASE / "manifest.json", MANIFEST_HASH))
    blob = pc.checked(BASE / pc.BLOB, BASE_HASH)
    parts = {k: pc.checked(alpha.REFERENCE / k, baseline["parts"][k]) for k in pc.PARTS[:-1]}
    prefix = b"".join(parts.values())
    pc.check(blob.startswith(prefix), "boot chain differs from protected Alpha")
    pc.check(b"root=" not in parts["bootargs"] and b"rdinit=/init" in parts["bootargs"], "RAM root")
    raw = gzip.decompress(blob[len(prefix):])
    old = pc.unpack(raw)
    pc.check(old[pc.HOOK][1] == alpha.HOOK, "init hook drift")
    pc.check(old["init_functions.sh"][1].count(b"storage operation blocked") == 11, "storage guard")
    pc.check(old["usr/bin/charging-policy"][1].endswith(b"exit 1\n"), "charge policy")
    pc.check(pc.sha(old[UI][1]) == baseline["overlay"][UI], "previous UI")
    ui = (alpha.BUILD / ("cinema-target" + revision) / alpha.TARGET / "release/repados-ui").read_bytes()
    pc.arm64(ui)
    pc.check(b"Multimedia Alpha 1" in ui and b"/dev/snd" in ui, "multimedia UI missing")
    mode = old[UI][0]
    pc.check(mode == 0o100755, "unexpected UI mode")
    raw += pc.entry(UI, ui, mode) + pc.entry("TRAILER!!!")
    result = prefix + gzip.compress(raw, compresslevel=9, mtime=0)
    pc.check(len(result) < 128 * 1024**2, "exceeds private Alpha envelope")
    files = pc.unpack(gzip.decompress(result[len(prefix):]))
    pc.check(files == old | {UI: (mode, ui)}, "unexpected archive change")
    audit = alpha.audit(parts, files)
    pc.check(audit == baseline["audit"], "hardware scope changed")
    meta = dict(status="OFFLINE_ONLY", purpose="J81 native Cinema diagnostics only",
                browser_included=False, audio_validated=False, hardware_tested=False,
                baseline_sha256=BASE_HASH, payload_sha256=pc.sha(result),
                size=len(result), audit=audit, ui_sha256=pc.sha(ui),
                effective_entries=len(files), changed_entries=[UI])
    return {pc.BLOB: result, "manifest.json": (json.dumps(meta,sort_keys=True,indent=2)+"\n").encode()}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--assemble",action="store_true")
    parser.add_argument("--revision", choices=["", "-r2"], default="")
    args = parser.parse_args()
    os.umask(0o077)
    expected = candidate(args.revision)
    dest = alpha.BUILD / ("rmc-alpha1-j81-diagnostic" + args.revision)
    if args.assemble:
        dest.mkdir(exist_ok=False)
        for name,data in expected.items():
            with (dest/name).open("xb") as stream:
                stream.write(data)
    pc.check(not dest.is_symlink() and {p.name for p in dest.iterdir()} == set(expected), "inventory")
    for name,data in expected.items():
        path = dest/name
        pc.check(not path.is_symlink() and path.read_bytes() == data, name+" changed")
    print(dest, pc.sha(expected[pc.BLOB]), "offline J81 diagnostic only")
