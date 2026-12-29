cd ~/Documents/RePadOS

cat > AGENTS.md <<'EOF'
# RePadOS

## Mission

Build a production-quality Linux-based operating
system for unsupported Apple iPads.

The first reference device is:

- iPad Air 2 Wi-Fi (A1566)
- Product: iPad5,3
- Board: J81AP
- SoC: Apple A8X / T7001
- Architecture: ARM64
- RAM: 2 GB
- Storage: 64 GB
- Original OS: iPadOS 15.8.8

## Development host

- Apple Mac mini M4
- 16 GB RAM
- macOS 27
- Visual Studio Code
- Rust, Python and TypeScript

## Mandatory safety rules

- Preserve the original iPadOS installation.
- Initial boot experiments must be RAM-only.
- Never erase or repartition internal storage.
- Never mount internal storage read-write.
- Never execute restore or flashing commands.
- Require explicit user approval before sending
  experimental boot payloads to physical hardware.
- Inspect upstream scripts before execution.
- Keep a documented recovery procedure.
- Do not bypass commercial streaming DRM.

## Engineering principles

- Reuse proven upstream implementations.
- Pin external dependency revisions.
- Prefer reproducible builds.
- Maintain automated tests and hardware logs.
- Distinguish verified features from assumptions.
- Never fabricate successful hardware tests.
- Optimize for 2 GB RAM and the A8X processor.
- Use Rust for new system services where practical.
- Use lightweight web technologies for the UI.

## Initial milestone

Boot a Linux kernel and initramfs entirely in RAM,
obtain an interactive shell, and reboot successfully
back into the original iPadOS installation.

Investigate the verified PongoOS bootm and Hoolock
m1n1 boot path before attempting hardware boot.

The final goal is a usable multimedia tablet,
not merely a Linux boot demonstration.
EOF
## Task evidence

Keep a separate local log in logs/ for every engineering task, including failures.
Use sh scripts/alpha-validate.sh or sh scripts/alpha-check.sh for automatic
per-step logs. For other reviewed offline commands use
python3 scripts/task_log.py TASK COMMAND [ARGS...].
Record manual edits, results and the next step in docs/AUTONOMOUS_PROGRESS.md.
Include log paths in the handoff. Keep secrets, keys and private data out of logs.
