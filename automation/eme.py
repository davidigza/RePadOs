from pathlib import Path
from tempfile import TemporaryDirectory
import shutil
import subprocess as sp
import hashlib

out=Path('build/alpha1-eme.iso').resolve()
if out.exists():
    raise SystemExit("existing media retained")
with TemporaryDirectory(dir=out.parent) as tmp:
    root=Path(tmp)
    shutil.copyfile('logs/alpha1-shaka/node_modules/shaka-player/dist/shaka-player.compiled.js',root/'shaka.js')
    for file in ('authorized.py','authorized.js'):
        shutil.copyfile(Path('research/multimedia/eme')/file,root/file)
    for path in sorted(root.iterdir()):
        print(path.name,hashlib.sha256(path.read_bytes()).hexdigest())
    sp.run(['hdiutil','makehybrid','-iso','-iso-volume-name','EME','-o',out,root],check=True)
