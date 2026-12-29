"""Verify review inputs offline. No fetch, checkout, build or device operations."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
UP = ROOT / "upstream"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def git(path, *args):
    return subprocess.check_output(["git", "--no-optional-locks", "-c", "core.fsmonitor=false",
                                    "-C", str(path), *args], env=dict(
        os.environ, GIT_NO_LAZY_FETCH="1"))


def snapshot():
    revisions = {}
    for name in ("ipad-nixos", "hoolock-docs", "orchard", "pongoOS"):
        path = UP / name
        if not (path / ".git").exists() or git(path, "status", "--porcelain", "--ignore-submodules=none"):
            sys.exit(f"Missing or modified checkout: {name}")
        rev = git(path, "rev-parse", "HEAD").decode().strip()
        if git(ROOT, "rev-parse", ":upstream/" + name).decode().strip() != rev:
            sys.exit(f"Gitlink mismatch: {name}")
        revisions[name] = rev
    lock = (UP / "ipad-nixos/flake.lock").read_bytes()
    nodes = json.loads(lock)["nodes"]
    inputs = {k: nodes[k]["locked"] for k in
              ("hoolockDocs", "hoolockLinux", "hoolockM1n1", "linuxAppleResources", "nixpkgs")}
    docs = UP / "hoolock-docs"
    pinned = git(docs, "show", inputs["hoolockDocs"]["rev"] + ":binaries/Pongo.bin")
    return dict(revisions=revisions, modules_sha256=digest((ROOT / ".gitmodules").read_bytes()),
                flake_lock_sha256=digest(lock), inputs=inputs, pinned_pongo_sha256=digest(pinned),
                checkout_pongo_sha256=digest((docs / "binaries/Pongo.bin").read_bytes()))


if __name__ == "__main__":
    actual = snapshot()
    if actual != json.loads((ROOT / "sources.lock.json").read_text()):
        sys.exit("Review required: source lock mismatch")
    print("Four checkouts, gitlinks, flake lock and Pongo hashes match review.")
