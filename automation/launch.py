"""Generate or register a per-user launchd job for this checkout."""
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys

root = Path(__file__).resolve().parents[1]
label = "local.repados.rmc"
target = Path.home() / "Library/LaunchAgents" / (label + ".plist")
codex = shutil.which("codex")
if not codex:
    raise SystemExit("Local Codex CLI required")
settings = dict(Label=label, WorkingDirectory=str(root), StartInterval=3600,
    EnvironmentVariables=dict(RMC_CODEX=codex, PATH=os.path.dirname(codex)+":/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin:/nix/var/nix/profiles/default/bin"),
    ProgramArguments=[sys.executable, "scripts/task_log.py", "rmc-scheduled",
                      sys.executable, "-u", "automation/session.py", "--scheduled"],
    ProcessType="Background", Umask=63)
data = plistlib.dumps(settings)
if sys.argv[1:] == ["install"]:
    target.parent.mkdir(exist_ok=True)
    if not target.exists():
        with target.open("xb") as f:
            f.write(data)
    if target.read_bytes() != data:
        raise SystemExit("Existing job differs, preserving it")
    subprocess.run(["launchctl","bootstrap",f"gui/{os.getuid()}",str(target)],check=True)
else:
    subprocess.run(["plutil","-lint","-"],input=data,check=True)
