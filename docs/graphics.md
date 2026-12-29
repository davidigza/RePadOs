# RePadOS Graphics Engine v0.1.2

[Full-size preview](../build/home.png) · [Renderer](../shell/repados-renderer/src/lib.rs) · [Home](../shell/repados-ui/src/home.rs)

The owner reports a working J81 Linux 7.3.0-rc1 RAM session, USB Ethernet, three cores, 1928 MiB RAM, battery and thermal sensors, and simpledrm. This updates the earlier planning baseline. The previous gradient application was visually verified on hardware. The owner confirmed visible output on J81 during two v0.1.2 single-frame trials. The eight icons are visual tiles. There is no input handling or app launcher in this release.

## Build and preview

From the repository root, use Rust 1.100.1 with the aarch64-unknown-linux-musl standard library, Zig 0.17.1 and cargo-zigbuild 0.25.1. Python 3 is needed for deployment. On a new machine first populate Cargo's cache with the locked dependencies. The build scripts use frozen mode after that.

```sh
cargo fetch --manifest-path shell/Cargo.toml --locked
scripts/preview-ui.sh
cargo test --manifest-path shell/Cargo.toml --release --frozen
cargo run --manifest-path shell/Cargo.toml --release --frozen -- --bench-memory 20
scripts/build-ui.sh
python3 -IB scripts/deploy-ui.py
```

Open build/home.png in macOS Preview or VS Code. The default --demo uses fixed illustrative data for screenshot comparisons. Pass --preview to the script for local time and available host metrics. The PNG backend is a snapshot. Both backends draw through the same Rust scene. The script replaces the PNG each time.

[scripts/build-ui.sh](../scripts/build-ui.sh) verifies tool versions and font digests, remaps source paths, and produces build/apps/repados-ui-0.1.2 plus a SHA-256 sidecar. The earlier unversioned app remains intact. The workspace shares one Cargo.lock. A fresh Cargo target directory on the same host with the same Zig cache produced identical ELF bytes. Cross-host reproducibility remains untested.

## Architecture

* **Surface.** tiny-skia rasterizes paths, gradients, rectangles and circles with source-over alpha in premultiplied RGBA. The scene starts with opaque sky. Shapes clip to the pixmap. Glyph writes check bounds and blend coverage using the same premultiplied convention. [Original vector art](../shell/repados-ui/src/art.rs) uses a deterministic seed and no network or asset decoding.
* **Type.** ab_glyph rasterizes embedded, unmodified [Lato Light and Regular](../assets/fonts) from [Google Fonts](https://github.com/google/fonts/tree/main/ofl/lato). Preserve the [SIL OFL and copyright](../assets/fonts/OFL.txt) with redistributed builds. Hashes are pinned in assets/fonts.sha256. Current text supports simple left-to-right labels and kerning. Complex shaping and locale-aware dates are future work.
* **Presentation.** Display accepts a canvas and clipped damage regions. [fbdev](../shell/repados-renderer/src/fb.rs) queries FBIOGET_VSCREENINFO and FBIOGET_FSCREENINFO once at startup. It checks virtual dimensions, offsets, packed truecolor channels, stride and mapped length before writing. XRGB8888 output is B,G,R,0. Full-width contiguous writes group 32 rows. Padded and partial rows use positioned writes to preserve neighboring pixels. A failed transfer stops the process. Restart after a mode change. The reusable surface caps allocations at 8,388,608 pixels. Home intentionally accepts only 1536 by 2048 portrait. At stride 6144, one full transfer is 12,582,912 bytes.
* **Scheduling.** The immutable scene and current frame consume 24 MiB combined plus up to 192 KiB transfer scratch at J81 geometry. No continuous render loop. Every five seconds compare the new [status](../shell/repados-ui/src/status.rs) against the last one. Only changed clock/date, battery or metrics regions are restored, redrawn and sent. Idle polls issue zero display writes. This assumes exclusive framebuffer ownership. Console writes can invalidate the cache.
* **Telemetry.** Local wall time follows the system timezone and may default to UTC in initramfs. CPU reports process-available parallelism. RAM uses MemTotal minus MemAvailable from /proc/meminfo. Battery uses the first valid Battery capacity under /sys/class/power_supply. Missing data displays a dash. No guessed readings in live mode.
* **Next backend.** A DRM/KMS implementation can own card0, validate connector and mode, allocate dumb buffers with kernel pitch and present through Display. Maintain damage history or fully refresh stale back buffers before page flips. No hardware acceleration, vsync, tear prevention or DRM ownership is assumed.

## RAM-only deployment and measurements

The default deployment command verifies ELF architecture and hash offline. No hardware interaction is required for build, preview or tests. Only use the following workflow in an already approved, running J81 RAM session with an isolated USB link and no forwarding. Keep the existing boot and [recovery safety rules](j81.md) in effect.

1. Verify the Mac address 172.16.42.2 and tablet address 172.16.42.1. Confirm a functional Linux console on TCP 23, a writable /dev/fb0 and exclusive display access. Both HTTP and the console are plaintext.
2. On the Mac, python3 -IB scripts/deploy-ui.py --serve binds port 8042 for one file and accepts only the tablet IP. It prints a staging command and waits up to 120 seconds. Review that command before using it on the Linux console. It requires stat, mktemp, wget, sha256sum and chmod. It checks /tmp is tmpfs or ramfs, creates a private directory, downloads and verifies the digest, then prints the directory. It never starts the app. Stop if the RAM filesystem cannot be verified, is mounted noexec, or verification fails. Do not substitute persistent storage.
3. From that verified temporary directory, ./ui --once paints once. Check for correct colors, aligned edges, crisp glyphs and readings matching sysfs. ./ui --fb runs until Ctrl-C. Wait through a minute transition and compare untouched pixels. Stopping leaves the last frame visible. RAM files disappear at reboot.
4. ./ui --bench-fb 20 repeatedly rebuilds and writes complete frames. Record artifact hash, mode, battery, thermal conditions, count and both means. Render includes allocation, scene generation and text. Present includes XRGB conversion and kernel writes. It does not time panel scanout. Capture failures separately. Neither a single run nor these averages establish sustained FPS.

### Local evidence

Six Rust tests cover invalid geometry, padded viewport clipping, batching and error propagation, alpha compositing, sysfs and memory parsing, and pixel-identical dirty replay. Clippy passed with warnings denied on host and target. The M4 release memory benchmark over 20 full frames averaged 48.015 ms to render and 0.689 ms to convert and copy to RAM. See the J81 results below for the separate hardware measurements.

## J81 single-frame validation

Owner-supplied console readings from /tmp/repados012 on the RAM filesystem. Both invocations of `time ./ui --once` reported XRGB8888, 1536 × 2048, stride 6144, offsets 0/0 and 12,582,912 bytes.

| Run | Render ms | Present ms | Real s | User s | System s |
|---|---:|---:|---:|---:|---:|
| 1 | 250.491 | 7.263 | 0.30 | 0.23 | 0.02 |
| 2 | 262.918 | 8.209 | 0.32 | 0.25 | 0.01 |

The second exit status was 0. The first was not captured separately. The owner confirmed the physical display matched the intended design. Visual acceptance passed. Full-frame presentation succeeded. Clock rollover, partial transfer behavior and panel refresh rate remain unverified. These runs include a fresh scene build each time.

## J81 persistent home screen

The owner’s Linux console transcript confirms that ./ui --fb ran as PID 5984 with one thread. RSS changed from 26,988 to 26,992 KiB, an increase of 4 KiB. Peak RSS reached 27,004 KiB. Virtual size stayed at 28,612 KiB. The interval was not timestamped, so these two readings cannot establish long-term memory behavior.

A single top sample showed 0% CPU for the UI and 10% for the separate /usr/sbin/msm-fb-refresher --loop process (PID 5855). Measure both over time before attributing idle CPU cost. The owner sent SIGTERM, waited for termination and regained the diagnostic prompt.

## J81 full-scene benchmark baseline, v0.1.2

Owner-supplied shell timing for 20 complete scene rebuilds per mode. Each run samples status once. Memory mode uses demo values, framebuffer mode uses live values.

| Destination | Render ms | Present ms | Wall s | User s | System s | Frames per wall second |
|---|---:|---:|---:|---:|---:|---:|
| RAM | 240.158 | 3.772 | 4.91 | 4.69 | 0.15 | 4.07 |
| fb0 | 247.961 | 7.170 | 5.17 | 4.77 | 0.23 | 3.87 |

Rendering accounts for 97.19% of the two measured fb0 stages. The 3.398 ms presentation difference compares separate runs and cannot isolate kernel time. The loop recreates Home each iteration. It does not measure cached updates, distinct displayed frames or vsync.

PID 5855 had /dev/fb0 open read-write on fd 3, parent 1, one thread and 516 KiB RSS. Its sleeping state was instantaneous. No cmdline output was captured. The earlier top snapshot showed --loop. No refresh rate or display dependency has been established.

The local build/linux-v0.1/initramfs.gz contains etc/postmarketos-mkinitfs/hooks/00-msm-fb-refresher.sh, which launches /usr/sbin/msm-fb-refresher --loop in the background. The active RAM image was not hash-matched.

## J81 refresher CPU sample

The running hook and cmdline confirm msm-fb-refresher --loop. PID 5855 retained start time 1583. User ticks increased by 2 and system ticks by 2280. Aggregate CPU ticks increased by 17019 across three cores. This estimates 13.41% of total capacity or 40.23% of one core. Uptime readings were 57.86 s apart. Manual sampling skew limits precision. The process slept in hrtimer_nanosleep at one observation. Zero write syscalls do not exclude ioctl activity.

Static inspection of the local ARM64 refresher (SHA-256 e3c841b427b55f941b1898b28d7f3d7f6eb05cb07da33855ccbd98dab0fde86d) shows a setpriority request of -20, ioctl 0x4600, then a loop with ioctl 0x4606 at 0xaec and usleep(16666) at 0xaf4. The delay follows the ioctl. Actual cadence, visible effect and power savings are unknown. Verify the running binary hash before assuming equivalence.

## J81 device confirmation and proposed reversible trial

The owner verified the installed refresher SHA-256 against the analyzed copy. Both fb0/name and /proc/fb show simpledrmdrmfb. DRM card0 and card0-Unknown-1 point to the platform framebuffer. The single schedstat reading (1229711785449, 155264857, 109639) is cumulative.

The bq27545-battery gauge reported 51%, discharging, 28.2 °C, 280 cycles, 3.803 V, −679 mA and −2.580 W average. The j81-d2207-charger reported a 100 mA input limit. This snapshot cannot attribute power to the refresher. No charging changes are part of the trial.

[Manual trial](../scripts/j81-refresher-trial.sh) was run manually by the owner as recorded below. No arguments performs preflight. Only after explicit approval, --approved-trial requests a temporary pause. It targets this session exclusively (PID 5855, start tick 1583), requires both executable hashes and tmpfs, and compares ten-second schedstat windows with the helper running and paused. Use a quiet console and exclusive UI access. It redraws across a minute boundary. Confirm the new minute before resume. A fallback child attempts SIGCONT after 25 seconds. This is best effort, not a guarantee against process group loss. Keep a second console available. A successful test would establish single-frame visibility while paused, not partial update support or energy savings.

## J81 controlled pause result, v0.1.2

The owner ran the approved RAM-only trial. Checksums for /proc/5855/exe and ./ui matched. Before Resumed, the owner saw the new minute after a fresh --once draw. The panel stayed on without flicker or corruption. The helper resumed and the console returned.

| Condition | Uptime interval (s) | Helper CPU (s) | Aggregate busy ticks / total | Render / present (ms, one frame following interval) |
|---|---|---:|---:|---:|
| Running | 3373.37–3383.44 | 3.980295863 | 419 / 3042 | 243.868 / 7.580 |
| Stopped | 3384.81–3394.83 | 0 | 0 / 3006 | 239.720 / 7.909 |

Helper CPU was 39.53% of one core during baseline. Its schedstat runtime stayed at 1341116341147 ns during the paused interval and reached 1341507506812 ns after resume. Aggregate busy time includes interrupts. The intervals exclude the two draws. Battery power_avg samples in W were −2.61 and −2.58 running, −2.88 and −2.30 paused, −2.49 after resumption. Short, filtered samples do not establish energy savings.

The external loop is unnecessary for the observed full-frame update under simpledrmdrmfb. Keep the existing boot image unchanged. Test persistent --fb partial updates under a separately approved reversible pause before evaluating a J81-only image without the hook. Cold boot, wake and long idle remain untested without the helper.
