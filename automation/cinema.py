"""Reproducible inputs for the private offline touchscreen VM."""
from pathlib import Path
import hashlib
import shutil
import subprocess as sp
import tempfile

out = Path('build/alpha1-cinema.iso').resolve()
if out.exists():
    raise SystemExit('Existing lab ISO retained')
out.parent.mkdir(exist_ok=True)
src = Path('shell/multimedia')
with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
    root = Path(tmp)
    sp.run(['rustc','--edition','2021','--target','aarch64-unknown-linux-musl',
            '-C','opt-level=s','-C','strip=symbols','-C','linker=rust-lld',
            src/'launcher.rs','-o',root/'cinema'],check=True)
    for name in ['home.html','home.js','home.css']:
        shutil.copyfile(src/name,root/name)
    shutil.copyfile('scripts/rmc-integration.py',root/'probe.py')
    shutil.copyfile('logs/rmc-media/720.mp4',root/'720.mp4')
    rows = []
    for path in sorted(root.iterdir()):
        with path.open('rb') as f:
            rows.append(hashlib.file_digest(f,'sha256').hexdigest()+'  '+path.name+'\n')
    print(''.join(rows))
    (root/'sha256sums').write_text(''.join(rows))
    sp.run(['hdiutil','makehybrid','-iso','-iso-volume-name','CINEMA','-o',out,root],check=True)
