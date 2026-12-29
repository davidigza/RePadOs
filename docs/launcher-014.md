# RePadOS v0.1.4 · J81 launcher

[Home](../build/home-014.png) · [Sistema](../build/system-014.png) · [Input](../shell/repados-ui/src/input.rs) · [Launcher](../shell/repados-ui/src/launcher.rs)

The launcher starts on Settings. Short volume presses select tiles. A short physical Home press opens the selected panel or returns home. Power and key repeats are ignored. No exclusive input grab. Sistema is a built-in read-only panel for CPU, RAM, battery, input and display. Other tiles show their development status. Input events use ARM64 evdev, Type B slots with axis ranges queried at runtime and kernel-provided orientation. Taps activate on release. Dragging beyond 45 pixels on either axis or adding another finger cancels. Input loss stops the process.

Run scripts/build-ui.sh to build. Use --launcher for live interaction and --smoke for simulated application actions on Linux. On the Mac use --home-demo PATH.png or --system-demo PATH.png with the release host binary. Demo data is synthetic.

## Hardware evidence

The 2,892,536-byte static ARM64 executable matched 67db3c3e958fb14af1d2cb81105821a831d10e4d5337af2fc871d19180ba771f in /tmp/repados014/ui on tmpfs. The smoke run produced Down(1299,1518), Up with open=true, Home with open=false. These were synthetic actions. The live process opened /dev/input/event0 and /dev/fb0 and survived console disconnect. Its initial resident size was 27252 KiB. Check the RAM log with tail /tmp/repados014/launcher.log. Stop only the matching process from the Linux console.

```sh
p=$(cat /tmp/repados014/launcher.pid)
[ "$(readlink /proc/$p/exe)" = /tmp/repados014/ui ] && kill -TERM "$p"
```

## Remaining touchscreen work

The current 7.3.0-rc1 kernel exposes only gpio-keys. SPI3 is enabled and apple-z2 is registered. Both the live tree and local DTB lack a touchscreen child. No J81 firmware was found in the local initramfs or workspace. The Orchard 15.8.8 recipe uses J81.mtprops, profile C1F15,2. Keep private assets outside Git. Run python3 -IB scripts/check-j81-touch.py --dtb PATH --firmware PATH to check an offline candidate. The existing tree fails as expected.

Review [Orchard touch evidence](../upstream/ipad-nixos/docs/orchard-j81-touch.md) and [the recipe](../upstream/orchard/devices/j81/firmware.json) before assembling a separate RAM-only candidate. Validate the matching kernel, calibration alias, clocks, regulators and storage exclusion. A new boot requires explicit approval. No live SPI configuration or firmware injection was attempted.

### Physical button validation

The owner confirmed navigation on J81. The live gpio-keys log recorded three open/return cycles on tile 7 (Sistema) and a complete selection sequence 7 → 6 → 5 → 4 → 3 → 2 → 1 → 0 → 7. The log records resulting state, so it only independently demonstrates decrement and wraparound. The final recorded state was the home screen with Settings selected. Touch remains unverified.
