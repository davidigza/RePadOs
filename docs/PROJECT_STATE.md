# RePadOS project state · 2026-12-31

The current board is iPad5,3 (A1566 J81AP T7001). Phase 30–33 evidence supersedes the earlier missing-touch notes in launcher-014.md. No device access is authorized in the autonomous session.

## Current multimedia checkpoint · RMC.3B.7E-A blocked on frame drops

- Verified offline in ramstage1 at C2–C4. Weston Pixman kiosk, sandboxed native Wayland Chrome presentation and virtual PipeWire AAC audio passed. See [progress and log IDs](AUTONOMOUS_PROGRESS.md#2026-12-31--ram-multimedia-c2c4). ramstage1 is now a clean, offline backing disk. Never boot it writable under its child.
- Active lab at handoff is rammedia2 (HVF, 3 virtual CPUs, 1966 MiB, no swap, loopback only, Debian 6.12.117+deb13-arm64). ISO build/rmc2a-payload-v3.iso contains both verified fixtures. Pinned C1, original and optimized image hashes are in scripts/ram-session.py. Keep the 7.4.0 physical candidate separate.
- Best observed 12 s 480p30 result was 4/365 dropped (1.096%, fails ≤1%), zero additional OOM kills, 1100452 KiB lowest sampled available, memory recovered. Desktop log ~/Desktop/RePadOS-Logs/RMC-3B7E-A-Smoke5-20261231-143024.log and logs/2026-12-31T13-30-24.509485+00-00-3B7E-A-Smoke5-103cb854.log. Guest /home/rmc/ram-session.rewn97jO/test.sh SHA256 517a3787958e9edbae75d76bcb854dfbebb1a450d5c9d43203ef985e129175cd.
- Next diagnostic is to correlate frame drops with presentation intervals and PipeWire timing before further changes. Start from the 16 ms full-screen software baseline with `python3 -Bu scripts/ram-session.py 480` under task_log and Desktop tee. Do not retry unchanged for acceptance. The 16 ms setting is a research candidate based on short runs only.
- Untested sustained mode needs continuous sync instrumentation and loop-counter validation. Defer 1800 s until smoke passes. Then 720p (prior HVF 2.86%, TCG 4.23% exceed 2%), authorized EME after network approval, reproducible rootfs integration, RAM-only physical integration after approval, then commercial tests. Prior hardware display/touch evidence only for this path. Physical playback, speaker safety, RAM Widevine and commercial playback remain unverified. Production disabled.

## Physical evidence before this iteration

* Phase 29i and 30f/g document the isolated RAM image, high-speed USB ECM, recovery console, 1536 × 2048 display, Apple Z2 on event1, five contacts at once, 7624 events, 669 reports, 18 contacts, 0.03 ms mean event latency during the sample. No reported frame errors in the examined period.
* Phase 31d and owner report confirm launcher 0.1.4 tap navigation and cancellation with multiple fingers. RSS 28108 KiB. Owner reports ~76 MB system use and ~1786 MB available and successful return to iPadOS. Earlier button-only experiments used a different kernel.
* Phase 32h–j and 33d document a second successful boot, touch retained, D2207 read-only module loaded manually, bound to 20a110000.i2c:pmic@3c:charger. Gauge battery was discharging, 25.1 °C, 280 cycles, 7340 mAh design, −576000 µA. The 100000 µA input limit, 3150000 µA charge ceiling and 500 mA descriptor have distinct meanings. Active charging is unverified.
* The transfer timeout in phase 30e/33c alone is inconclusive. The later Linux logs are the evidence of boot.

## Local provenance

Verified both m1n1-linux.bin hashes under upstream/ipad-nixos/artifacts/live/private and the external module under artifacts/live/gcroot-repados-d2207.

| Artifact | SHA-256 |
|---|---|
| repados-touch-isolated-20261227-194301 | 1a78c2033667378a20871c4235994e30b32f2ec0b4554f25c87e66224aa606a0 |
| repados-power-readonly-20261228-094712 | 0ee971f78f573d27ae00a52689550ca674eb0d4aba308db1b3f78d14f3e0f44b |
| j81_d2207_charger.ko | 023eeea85424d3dd6055ca89bc1356ea4344659263aa7f0cce17fe30ae37abdd |
| build/apps/repados-ui-0.1.4 | 67db3c3e958fb14af1d2cb81105821a831d10e4d5337af2fc871d19180ba771f |

The ipad-nixos e34f8b6 checkout has intentional local flake changes for Darwin m1n1 and the external read-only module. Keep these changes. The flake lock pins Orchard d214e537e60a901b1e746974d4ec93fea1b9e041 and Linux cee9395acd8043be0644b25c34bfa86623f2b935. The source and dev paths with Nix prefixes c3z66878 and pw5s9sng exist. The builder link points to /Volumes/Models/RePadOS/builder/nixos.qcow2. No VM, garbage collection or kernel rebuild needed. Original Git index unchanged. Pre-change source snapshot under build/backups/phase35.

## Phase 38E.5–38I • v0.2.0 Alpha r1

The latest physical evidence is [Phase 37 R2](validation/phase37-r2-hardware.md). Historical 9/9 physical UI checks and a sampled absence of internal block devices remain specific to R2. Return to iPadOS and charging recovery still need owner confirmation. The R2 SHA-256 remains 45818db81117c8382fa96f2f859af4516135da2dd658c4c17b14b7be98932e34.

The [offline candidate](validation/alpha-r1.md) is in build/repados-v020-alpha-r1. The Mac host exercised an independent System application, private graphics IPC, compositor, touch capture, crash recovery and fixture telemetry. ARM64 release binaries were cross-compiled. No emulated Linux execution or physical Alpha test occurred. The candidate uses the local launcher panel. Production native launch, executable verification and Linux isolation are pending. It deliberately omits automatic network recovery. Charging writes remain disabled.

See [progress](AUTONOMOUS_PROGRESS.md), [graphics architecture](architecture/ALPHA.md) and [power evidence](validation/alpha-power.md) for reproduction and remaining validation gates.
