# Graphics Engine v0.1.3 · J81 candidate

[Previous hardware baseline](graphics.md) · [Unchanged demo](../build/home-013.png)

Run scripts/build-ui.sh to build build/apps/repados-ui-0.1.3 with the frozen workspace lock. The old unversioned app and v0.1.2 are retained. The host preview matches the previous demo PNG byte for byte. The renderer caches at most 64 glyph coverage masks per face keyed by glyph, scale and exact position. It clears the cache at capacity and skips masks above 131072 pixels. Static icons remain in the base layer. Clock and date now update separately, as do CPU and RAM.

## Workloads

From shell, run cargo test --release --frozen and then the following commands.

```sh
cargo run --release --frozen -- --motion-memory 90
cargo run --release --frozen -- --clock-memory 90
```

Each workload presents a demo home once, times N synthetic updates paced at 30 Hz, then restores a live home after successful completion. The reflection moves across a narrow lake strip. Only the union of its old and new bounds is restored. The clock workload advances one synthetic minute per update. It exercises the real clock damage path with a fixed date. The legacy --bench-memory and --bench-fb modes still measure cold scene rebuilds.

| M4 memory mode, 90 updates | Bytes/update | Combined P50 / P95 / P99 ms | Rate | Deadline misses |
|---|---:|---|---:|---:|
| Reflection | 40440 mean | 0.381 / 0.516 / 0.595 | 29.95/s | 0 |
| Clock | 1249280 | 1.324 / 1.731 / 1.986 | 29.95/s | 0 |

Nearest-rank quantiles exclude pacing sleep, initial display and final restoration. Rate includes pacing. Deadlines reset after overruns. No panel timing or A8X performance is implied.

## Hardware gate

First J81 run completed below. Use a fresh private tmpfs directory, never overwrite the existing ui. The deployment script defaults to v0.1.3. Verify its digest before executing. After manual approval, first check ./ui --once, then ./ui --motion-fb 90 and ./ui --clock-fb 90 individually with the refresher active. Stop on corruption or errors.

The optional [persistent trial](../scripts/j81-partial-trial.sh) is separate. The deployment selector --partial chooses this script and --trial still selects the earlier v0.1.2 test. No argument to the shell script runs read-only checks. It is pinned to the current PID, start tick and hashes. Only with separate manual approval, --approved-partial starts ./ui --fb before pausing the helper across a minute transition. Confirm the new minute while paused. A child attempts resume after 25 seconds. Keep a second console for recovery and verify process identity before manual SIGCONT. No boot changes. The first trial completed and the helper resumed. This trial cannot demonstrate long-term power savings.

## J81 hardware results · 2026-12-27

USB console, Linux 7.3.0-rc1 aarch64, simpledrmdrmfb 1536×2048 XRGB8888 stride 6144. Verified /tmp as tmpfs. The staged /tmp/repados013/ui matched SHA-256 18e144699af4810de67a2948b766b1065d0109221b509dab5faefb6a9e22da84. Its first render/present took 304.871/6.768 ms. Adjacent runs of v0.1.2 and v0.1.3 took 248.993/6.131 and 243.658/7.197 ms. Rows 560–1759 read from fb0 matched across versions (SHA-256 ef47b989902c7fc48844f0ef50d4884f2700724aa06c7d8400bd93c23b153945).

| 90 updates with helper running | Render P50/P95/P99 ms | Present P50/P95/P99 ms | Combined P50/P95/P99 ms | Rate | Misses |
|---|---|---|---|---|---|
| --motion-fb | 1.539/1.581/1.600 | 0.556/2.618/2.701 | 2.079/4.134/4.202 | 30.00/s | 0 |
| --clock-fb | 3.459/4.270/8.179 | 4.615/6.055/6.256 | 8.266/10.136/13.109 | 30.00/s | 0 |

Persistent --fb trial script d05e0fda90c2dccfe59b8a20544b6e6a2e847b4e87537845c199780a616195af. PID 5855 was stopped at both readbacks. Clock rows 130–449 changed from 9da9a1f2bf2adef93fb597da47a687a71632f7190cb9d6ccae1a1afabec22773 at 15:30:52 to 0357e840cddcc7ca8b251197b22f02bcc6132cc636abf1fcf27a261a730a6a94 at 15:31:06. Control rows 1100–1159 retained 7e96ec583a5df17a9d9e53a8545b7453da949abe97e575cb0b3abc9df51f90f4. Helper runtime stayed at 1499835071939 ns for 14.02 s, then increased to 1502188309513 ns after resume. Final state S. The script stopped the test UI. This verifies framebuffer changes, not physical scanout, long-run stability or battery savings.
