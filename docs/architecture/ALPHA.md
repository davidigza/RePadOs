# Native graphics in 0.2.0 Alpha

The existing registry IPC remains read-only. Its private session now has one two-second budget across the handshake, request and response. Each partial operation recomputes the remaining timeout. There is no filesystem socket.

## Host contract

The test in apps/repados-system/tests/graphics.rs owns the display and the only foreground session. OfflineHome reuses the real tile coordinates, hit testing, cancellation and Home paint. A tap on tile 7 selects the built-in manifest. Registry registration enforces the identity, executable and capability allowlist. The test starts only Cargo's System binary with a literal mode, cleared environment, private stdin/stdout socket pair, discarded stderr and a separate process group. Only the test can do this. The production ProcessManager lock remains in place.

The SDK in system/repados-protocol/src/graphics.rs uses RPAD v1. A dedicated endpoint fixes the role. The child sends Hello with the System graphics identity. The host echoes that identity and sends a Status with either zero bytes or a checked 14-byte archived power observation. The child allocates its canvas and loads its font before acknowledging readiness. Only then does Starting become Running. A request at sequence 2 draws the initial frame. Subsequent requests carry two little-endian u32 local coordinates. Stop is acknowledged without a frame. Only one request may be outstanding. Sequence numbers end at 64. The parent enforces an eight-second total session budget and drops the socket and reaps the direct child on failure. The child has no independent watchdog outside this harness.

A Status descriptor precedes exactly 12,582,912 bytes on the same ordered stream. These bytes are a separate fixed-size snapshot, outside the 64 KiB control payload. The display owner reads into one reusable staging buffer and validates size, opacity, focus and sequence before copying clipped rows to Canvas. Refocus forces a full copy. The renderer retains responsibility for framebuffer format and stride. No target temporary surface files, concurrent mutable mappings or framebuffer descriptors are needed. Sealed memfd remains a possible optimization after Linux tests of size seals, immutable handoff and fd lifetime. It would still require copying or changing renderer ownership.

Touch tokens increase for the compositor lifetime. Loss, a second press or a focus change cancels capture. Only matching releases inside the original surface produce local taps. ReturnHome belongs to the shell. The host harness exercises this boundary through teardown and repaint. Physical input continues through the R2 fallback.

## Security gate

The private endpoint and identity check assume a trusted local build tree. They do not authenticate an executable against replacement. No arbitrary application is admitted. Production needs verified immutable executable handles, descriptor closure, unprivileged UID, resource caps, process-tree containment, no-new-privileges, filesystem/device denial and syscall filtering with negative Linux tests. A process group alone cannot guarantee descendant cleanup. Require denial tests for storage, input and framebuffer opens, timeout/backpressure and failed sandbox setup before enabling launch. The embedded kernel config records compiled facilities only. There was no ARM64 Linux runtime test.

## Later platform work

The local ipad-nixos checkout at e34f8b6 reports BCM4350 association and HTTP on a different payload in README.md. Its docs/project-status.md records incomplete native GPU, audio and suspend support. Alpha contains Broadcom modules with PCIe disabled. Keep radio work isolated until the storage implications and firmware provenance and redistribution rights have been reviewed. Do not copy private firmware into a distributable image.

Retain the framebuffer until a J81 KMS driver and safe display handoff are demonstrated. Audio needs codec, clocks, routing and safe mute defaults. Suspend needs an independently verified wake and thermal observation path. A future browser evaluation could compare WPE WebKit and a lightweight local web UI on a constrained Linux host. Measure process-tree RSS, decode CPU, dropped frames and power with unrestricted local media before making a selection. No browser memory estimate or playback capability was verified here. One Retina RGBA allocation costs 12 MiB before compositor, staging or browser buffers.
