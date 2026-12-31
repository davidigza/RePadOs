# RMC.2B–2D guest probe

Host setup uses FFmpeg 9.1 with libx264 and native AAC. Generated media stays in ignored logs. Use a fresh output directory for each build. The generator verifies stream metadata and creates a SHA-256 manifest. The same 8-second runs on this host produced identical file digests. Cross-version encoder output may differ.

```sh
python3 scripts/task_log.py rmc2-fixtures python3 research/multimedia/fixtures.py logs/rmc-media
python3 scripts/task_log.py rmc2-http python3 -B research/multimedia/test_bench.py
python3 scripts/task_log.py rmc2-summary python3 -B research/multimedia/test_summary.py
```

Include bench.py, fixtures.py, measure.js, manifest.json, 480.mp4 and 720.mp4 together in the read-only research ISO under media/. Use only a disposable ARM64 Linux guest with external networking disconnected, stock sandboxed Chrome installed through its authorized package, a non-root Wayland session and audio output configured. Keep the hardware volume low. The test uses a quiet tone during the white flashes. The clips contain a repeating synthetic moving pattern and periodic pulses. Their decode cost cannot predict a particular commercial title.

Run as the guest desktop user. Capture stdout from each invocation separately. The quick probe plays the first eight seconds of **each** ten-minute clip. The full probe plays both files in sequence. Allow slower emulation to be measured separately from accelerated virtualization.

```sh
python3 -B /mnt/rmc/media/bench.py --seconds 8
python3 -B /mnt/rmc/media/bench.py --seconds 600
```

Chrome uses a disposable profile with local test autoplay and background networking disabled. The loopback server binds a random port, only serves the test app and media and rejects cross-origin reports. The script asks for temporary Widevine EME access with persistent state and distinctive identifier disallowed. No encrypted file, license request, service login or CDM export is involved. A timeout or unsupported configuration warrants investigation.

- Exit 0 means both clips advanced, presented some frames, produced a measurable Web Audio signal, and the EME request returned access. It does not certify performance, audible output, A/V sync, decryption or service playback.
- Exit 2 means at least one of those checks did not pass. Inspect the clip and EME events separately. A failed EME request does not stop clear media tests.
- Browser exit and watchdog timeout emit an event and return 1. CLI validation errors can exit before a summary.

For one complete run per JSONL file, use the following host-side analysis.

```sh
python3 scripts/task_log.py rmc2-analysis python3 -B research/multimedia/summary.py logs/guest-run.jsonl
```

Inspect per-clip dropped frames, playback time relative to wall time, waits and signal peaks. Guest samples span the full process including startup. CPU busy percentage excludes idle and iowait. PSI values count microseconds of some pressure. Missing PSI or OOM counters remain null. Sampled MemAvailable and swap are guest-wide. Five-second samples can miss short spikes. Assess peak cgroup memory, decoder backend, sustained quality, audio underruns and flash-to-tone sync independently. The EME API check cannot satisfy the licensed sample test in RMC.2D. Never log credentials, profile data or license traffic.
