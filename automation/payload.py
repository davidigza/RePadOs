"""Build only from a verified local deb and explicit test files."""
import hashlib
from pathlib import Path
import tempfile
import shutil
import subprocess

out = Path("build/rmc2a-payload-v3.iso").resolve()
out.parent.mkdir(exist_ok=True)
if out.exists():
    raise SystemExit("use a new payload name, existing ISO retained")
subprocess.run(["node", "verify/check.cjs"], cwd="logs/rmc1b", check=True)
with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
    root = Path(tmp)
    (root / "media").mkdir()
    shutil.copyfile("scripts/rmc-integration.py", root/"integration.py")
    shutil.copyfile("logs/rmc1b/stable.deb", root/"stable.deb")
    for name in ("install.sh", "run.sh"):
        shutil.copyfile(Path("automation/guest")/name, root/name)
    for name in ("bench.py", "profile_cleanup.py", "fixtures.py", "measure.js", "480.mp4", "720.mp4", "manifest.json"):
        src = Path("research/multimedia" if name.endswith((".py", ".js")) else "logs/rmc-media")
        shutil.copyfile(src/name, root/"media"/name)
    rows = []
    for p in sorted(root.rglob("*")):
        if p.is_file():
            with p.open("rb") as f:
                digest = hashlib.file_digest(f, "sha256").hexdigest()
            rows.append(f"{digest}  {p.relative_to(root)}\n")
    (root/"sha256sums").write_text("".join(rows))
    print("".join(rows))
    subprocess.run(["hdiutil","makehybrid","-iso","-iso-volume-name","RMC","-o",str(out),str(root)],check=True)
    subprocess.run(["tar","-tf",str(out)],check=True)
