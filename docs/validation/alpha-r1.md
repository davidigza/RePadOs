# RePadOS 0.2.0 Alpha r1 • offline release record

**Offline only. No authorization for a device transfer.** Reference board A1566, iPad5,3, J81AP, T7001. The Alpha feature labels the local fallback panel. The separate native System binary is packaged but stays dormant. Hardware success in [Phase 37](phase37-r2-hardware.md) belongs to the older R2 image. No boot, hardware probe, deployment, charging test or recovery test was performed here.

## Artifacts

From /Users/davidigza/Documents/RePadOS, the private output directory is build/repados-v020-alpha-r1. Keep it local because the inherited image includes device firmware. Only the versioned payload and manifest are written. Files are mode 0600. The output is verified on repeat runs and never overwritten.

| File | SHA-256 |
| --- | --- |
| m1n1-linux.bin (21,391,637 bytes) | 245ae61f7afa828f1672fa6edecb40a4e4486042936692cc59dd679af1ba1a84 |
| manifest.json | a0cf34be0f4a0457dc335eef1facff30b84e8024fc2d459a3c384d32f6bfe6b7 |
| embedded initramfs.gz | 6fc4d157ec2084be226b724d90ab33a3121a5fb766bd7bbbb7a15948e95bc385 |
| protected R2 m1n1-linux.bin | 45818db81117c8382fa96f2f859af4516135da2dd658c4c17b14b7be98932e34 |

The manifest records all binary, component, kernel config and lock hashes. Static executables are in build/alpha-target/aarch64-unknown-linux-musl/release and build/alpha-repeat/aarch64-unknown-linux-musl/release. The checked preview is build/alpha-preview/system.png.

## Reproduction

Run from the repository root with the preexisting Cargo cache, rustc 1.100.1, Zig 0.17.1, cargo-zigbuild 0.25.1, Python 3.15.3, zlib 1.2.12 and fdtget. Use the existing protected external artifacts at /Volumes/Models/RePadOS/artifacts/repados-integrated-v015-r2 and earlier local fixtures for historical Python regressions. Use a fresh log filename.

```sh
sh scripts/alpha-validate.sh
```

This runs frozen tests, formatting checks, host Clippy with warnings denied and frozen ARM64 release builds in two Cargo target directories. It exercises the additional UI feature, supervisor mocks, fixture watch loop, native debug benchmark and private assembly. Both builds use the same local compiler, Zig cache and pinned boot inputs. This checks same-host reproducibility. It does not rebuild the inherited kernel or prove independent toolchain provenance.

## Image checks and differences

The builder hashes R2 and verifies the concatenated split inputs against the same pin. It overlays only four static ELF64 AArch64 executables, the supervisor and the service hook. It parses every concatenated newc archive in memory and compares all 140 effective entries. R2's init retains its terminal loop, no disk root argument, 11 blocked storage functions, disabled legacy charging policy and pinned read-only D2207 module. PCIe is disabled in the DT. The embedded kernel reports modular NVMe, no Apple NVMe and no built-in APPLE_ASP option. No storage module occurs in the six-module inventory. Generic MTD support exists. These checks cover known paths and cannot establish the absence of all writes or runtime block exposure.

The new hook starts touch and the supervisor without initiating a remote shell, DHCP or USB networking. Inherited recovery binaries remain in the archive. R2 USB recovery results do not carry over. The supervisor uses the reviewed v0.1.1 source with a 60-second readiness loop, three attempts per service, 8 KiB log rotation with one previous file and bounded termination of direct children. The host mock compresses the waits. The Alpha supervisor omits R2 printk changes, so console interference remains possible. Power and UI readiness beyond process existence must still be verified on Linux.

## Manual validation gate and rollback

1. Keep this release on hold until the owner confirms the earlier iPadOS return, normal charging, backup, buttons and battery condition. Independently review the changed recovery path, kernel configuration, DT, storage controls and evidence capture. Require a reviewed way to observe mounts, service status and power without an open network shell.
2. Before any device action, present a separate exact session plan naming the device and payload digest. Require explicit owner approval. Limit any future trial to one RAM-only boot with no retries, install, storage mounts or charge controls.
3. During an approved trial verify display geometry, usable Home, touch, Alpha fallback label, return gesture and service stability. Check only read-only observations for storage exposure, thermal state, battery current and missing sensors. Abort on unexpected storage, heat, instability or lost control. Do not expect the host-only native lifecycle to run.
4. Use the [existing recovery procedure](../j81.md#recovery). Disconnect, decline any restore or update, and use the documented Home and top button recovery if frozen. Verify normal iPadOS unlock, representative data and charging separately with the owner. Stop for data-preserving service if recovery fails. Keep R2 immutable. Rolling back offline means setting the candidate aside.

## Final result

logs/alpha-final01.txt records exit-success validation in both target directories. Each passed 132 distinct Rust tests and 31 Python tests. The Rust count includes the original 96 plus 26 historical UI, renderer and power cases and ten new cases. Sixteen repeated shell feature tests are excluded. Both passes also completed host Clippy, rustfmt checks and frozen cross-builds. The byte comparison passed for both generated packages and the existing candidate on disk. No claim is made for ARM64 execution or physical performance.
