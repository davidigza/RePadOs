# RePadOS Integrated v0.1.5 R2

Date: 2026-12-28
Device: Apple iPad Air 2 WiFi (J81 / iPad5,3)
SoC: Apple A8X
Kernel: Orchard Linux 7.3.0-rc1

## Artifact

Path:
/Volumes/Models/RePadOS/artifacts/repados-integrated-v015-r2/m1n1-linux.bin

SHA256:
45818db81117c8382fa96f2f859af4516135da2dd658c4c17b14b7be98932e34

## Validation

- Offline tests: 14/14 passed.
- Physical UI checks: 9/9 passed.
- Automatic launcher startup: PASS.
- Multitouch: PASS.
- Home navigation: PASS.
- Framebuffer rendering: PASS.
- USB recovery: PASS.
- Supervisor startup: PASS.
- Power Manager startup: PASS.
- Internal block storage exposure: none observed.
- Internal storage mounts: none observed.
- Service restarts: none observed.
- Return to iPadOS: pending confirmation.

## Performance

- Display: 1536x2048.
- Framebuffer: XRGB8888.
- Stride: 6144 bytes.
- CPU cores: 3.
- Total memory: 1929 MiB.
- Initial free-reported used memory: 77 MiB.
- Initial available memory: 1784 MiB.
- Launcher maximum sampled RSS: 28904 KiB.
- Power Manager maximum sampled RSS: 5692 KiB.
- Supervisor sampled RSS: 1072 KiB.
- Last observed uptime: 767.63 seconds.
- No service restarts observed.

## Power

- Battery capacity: 74%.
- Battery temperature: 25.8-26.3 C.
- Battery cycles: 280.
- Battery health: Good.
- USB state: Configured.
- Input current limit: 100000 uA.
- Reported charge current ceiling: 3150000 uA.
- Battery status: Discharging.
- Charging authorization: none.
- Charging writes: disabled.

## Remaining limitations

- Charging is not functional.
- Long-duration memory stability is unverified.
- Physical FPS and end-to-end latency are unverified.
- Continuous service telemetry is not retained.
- WiFi, audio and GPU acceleration remain unverified.
- Application tiles currently open panels, not independent apps.
- Return to iPadOS must be confirmed.

## Safety

RAM-only experimental execution.
Preserve all reference artifacts.
No internal storage modifications authorized.
No charging register writes authorized.
No unattended experimental device boots.
