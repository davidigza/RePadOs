# Alpha offline work

Baseline on December 28. Initial index contains staged submodules and a modified ipad-nixos checkout. Project sources are largely untracked. No staging. All four revisions match sources.lock.json. Use cargo-zigbuild --version (0.25.1), Rust 1.100.1, Zig 0.17.1. No qemu-aarch64 on PATH.

sh scripts/alpha-check.sh passed 96 original tests, 26 power/UI/render tests and 21 Python tests. logs/alpha-baseline01.txt records R2 verification at both boundaries. The supervisor source is v0.1.1. hardened_candidate.py generates v0.1.2 in the R2 overlay. Keep these separate.

## Graphics, IPC and power

Changed system/repados-protocol (deadline.rs, graphics.rs and exports), repados-app-manager/src/ipc.rs, repados-compositor (compositor.rs and pixels.rs), repados-power (lib.rs and main.rs), shell/repados-ui (Cargo.toml, lib.rs, main.rs and launcher.rs), apps/repados-system (Cargo.toml, Cargo.lock, main.rs, diagnostics.rs and tests/graphics.rs). Existing pinned renderer and power code are reused. The app has no new independent third-party runtime beyond the renderer dependency graph.

logs/alpha-graphics01.txt exposed reuse of a stale contact token on reopen. The test now uses increasing tokens and asserts stale rejection separately. logs/alpha-graphics02.txt records the four-cycle pass. logs/alpha-full02.txt exposed private Home state access across the UI library boundary. Moving motion into the library kept private fields private. The complete runs logs/alpha-full03.txt and logs/alpha-repeat01.txt then passed before the final three negative cases were added.

## Candidate and evidence

Added scripts/alpha-check.sh, alpha-validate.sh, alpha_candidate.py, alpha_bench.py, alpha_power_check.py, tests/test_alpha.py and a template hook in tests/test_supervisor.py. Updated docs/architecture and docs/validation. Build and log directories are ignored. No commit was made. The repository began with untracked source so git diff alone cannot inventory this work.

The separate benchmark logs/alpha-bench01.txt measured 20 host debug launches, median ready 2.701 ms, three-frame cycle 102.625 ms, draw plus transport 32.671 ms and 15,552 KiB peak child RSS. A 60-frame session reused a 12 MiB receiver. These figures exclude display scanout. No allocation profiler, sustained leak test, physical FPS or touch latency result is available. The watch loop evidence is in logs/alpha-power01.txt. The package record is logs/alpha-package01.txt. See [release record](validation/alpha-r1.md) for all hashes and recovery gates.

## Resume

Run sh scripts/alpha-validate.sh from the repository root with the mounted local artifact volume. A changed payload requires a new output name. Keep the existing private release intact. No qemu-aarch64, qemu-system-aarch64, vfkit or limactl was found on PATH. The existing Nix builder image was left untouched. Next engineering work is an isolated ARM64 Linux runtime test with no device or private volume passthrough. Validate inherited descriptor policy, executable identity and sandbox failure paths before connecting native launch to the device UI. Preserve the local fallback and review recovery without remote services before any hardware proposal.

## Final run

sh scripts/alpha-validate.sh > logs/alpha-final01.txt 2>&1 exited 0. Both passes ran 148 Rust test executions including 16 repeated shell feature checks, giving 132 distinct Rust tests. Each pass also ran 31 Python tests. The distinct total is 163. Host Clippy with -D warnings, formatting, frozen ARM64 builds, fixture watch, benchmark, byte comparison and R2 verification passed. Payload SHA-256 is 245ae61f7afa828f1672fa6edecb40a4e4486042936692cc59dd679af1ba1a84. No device commands executed.

## Automatic task logs • 2026-12-28

AGENTS.md records the per-task evidence rule. scripts/task_log.py creates exclusive private UTC logs with command, output, duration and exit status. Captured command output is capped at 1 MiB per file. scripts/alpha-check.sh and scripts/alpha-validate.sh now call it automatically. Standalone commands need the wrapper. Manual work is summarized here.

The full validation passed again. See logs/2026-12-28T14-01-05.272642+00-00-alpha-validate-702b7321.log for the run and its child paths. The intentional log-test failure verified exit 23. See logs/2026-12-28T14-01-16.870380+00-00-verify-logging-d111685f.log for logger checks. No ARM64 runtime was found on PATH in logs/2026-12-28T14-01-16.817955+00-00-arm64-inventory-f917152e.log. Next, identify an isolated Linux ARM64 environment for the static binaries without USB, network or private volumes.


## Phase 39D.1D.5C.2 — Hardened surface validation

Status: PASS.

- Linux ARM64: 31 tests passed, zero failures.
- Hardened memfd surfaces use MFD_NOEXEC_SEAL.
- Five required seals, including F_SEAL_EXEC.
- Seals are checked before file size validation.
- Executable permission changes are rejected.
- Transparent pixel fixture updated to satisfy the new sealing policy.
- 1000 adversarial packets tested without detected descriptor leaks.
- Backpressure recovery validated.
- No orphan processes.
- Previous independent-process validation: 24 cycles, 288 MiB.
- Hardened ARM64 test executable SHA256:
  6e58c4d9edc1ef631be2334526c0d736b688b34e4c27280b5cbfed4a78322a7a
- Evidence: logs/phase39d-1d5c2-hardening-guest.log
- Protected R2 and Alpha r1 artifacts verified.
- No physical device commands executed.

Next: Phase 39D.1D.5C.3, selective graphics seccomp profile.

Requirements:
- Preserve the existing runtime seccomp profile.
- Restrict memfd creation flags.
- Restrict surface sizes.
- Restrict fcntl commands.
- Restrict descriptor transfer to the dedicated graphics channel.
- Reject executable memory mappings.
- Preserve filesystem, network and hardware isolation.
- Validate positive and negative syscall cases on Linux ARM64.
- Enforce bounded outstanding surfaces at the supervisor level.
- Repeat hardened multiprocess tests.
- No physical iPad validation without explicit owner authorization.



## Phase 39D.1D.5C.3C — Graphics seccomp validation

Status: PASS.

- Linux ARM64 kernel 6.18.71.
- Original runtime seccomp profile preserved.
- Graphics BPF profile installed successfully.
- Sandbox unit tests: 10 passed, zero failures.
- 23 forbidden syscall invocations rejected.
- Secure memfd creation validated.
- Retina surface size: 12582912 bytes.
- Complete surface sealing validated.
- Read-only mapping validated.
- Executable mmap and mprotect denied.
- Invalid memfd flags and sizes denied.
- Descriptor duplication denied.
- Unauthorized sendmsg arguments denied.
- Network and filesystem access denied.
- Supervisor unaffected.
- No orphan processes.
- Protected artifacts verified before and after.
- Evidence: logs/phase39d-1d5c3c-graphics-seccomp-guest.log

Next: Phase 39D.1D.5C.4.

Pending requirements:
- Enforce RLIMIT_FSIZE for graphics producers.
- Protect the dedicated graphics descriptor.
- Validate real Rust surface creation under seccomp.
- Validate SCM_RIGHTS transfer under seccomp.
- Verify receiver-side pixel integrity.
- Bound outstanding shared-memory allocations.
- Repeat hardened multiprocess regression tests.
- Preserve the original runtime filter.
- No physical device commands without authorization.


## Phase 39D.1D.5C.4C.2 — Rust graphics sandbox integration

Status: PASS.

- Real Rust surface library executed under graphics seccomp.
- Linux ARM64 kernel 6.18.71.
- UID/GID 20001.
- Surface size: 12582912 bytes.
- Five required seals verified.
- Complete pixel integrity verified.
- Read-only mapping validated.
- Surface released successfully.
- RLIMIT_FSIZE enforced.
- Dedicated graphics descriptor protected.
- Supervisor unaffected.
- Zero orphan processes.
- All required validation markers verified.
- Protected artifacts unchanged.
- No physical device commands executed.

Evidence:
logs/phase39d-1d5c4c2-graphics-surface-fixed.log

Next: Phase 39D.1D.5C.4D.
Validate SCM_RIGHTS transfer from an isolated producer
to a trusted supervisor.


## Phase 39D.1D.5C.4D.3

Status: COMPLETE

- Native ARM64 Linux validation passed.
- 24 independent sandboxed Rust producers.
- 24 sealed Retina RGBA8888 surfaces.
- 301989888 cumulative transferred bytes.
- 75497472 verified pixels.
- Surfaces remain valid after producer exit.
- Zero descriptor leaks and orphan processes.
- Supervisor identity preserved.
- PROCESS_TIMING_US p50=27477 p95=29847 max=32205
- Python validator corrected and revalidated.
- Protected artifacts unchanged.
- No physical device commands executed.

Remaining security requirements:

- Authenticate each producer using kernel-supplied
  per-message credentials.
- Enforce cumulative shared-memory budgets.
- Validate malformed and unauthorized packets.
- Integrate with the production compositor.
- Avoid claiming physical iPad performance
  from virtualized measurements.

Evidence:
logs/phase39d-1d5c4d3-graphics-transfer-fixed.log

## Phase 39D.1D.5C.4E.3B — Credential authentication

Status: COMPLETE.

- Linux ARM64: 41 tests passed.
- Zero test failures.
- Ten credential authentication tests passed.
- 1000 wrong-identity packets rejected.
- 1000 additional adversarial packets rejected.
- Zero descriptor leaks.
- Zero orphan processes.
- Authenticated Retina surface validated.
- Recovery after rejected credentials validated.
- Protected artifacts unchanged.
- No physical device commands executed.

Evidence:
logs/phase39d-1d5c4e3b-authentication-guest.log

Next: authenticate real sandboxed producers
using kernel-supplied PID, UID and GID.

## Phase 39D.1D.5C.4E.4B — Authenticated isolated graphics

Status: COMPLETE.

- Linux ARM64, HVF, 2048 MiB, 3 vCPU.
- 24 independent authenticated producers.
- Kernel-supplied PID, UID and GID verified.
- UID/GID 20001.
- 24 sealed Retina surfaces validated.
- 301989888 cumulative bytes transferred.
- 75497472 pixels verified.
- Five surface seals verified.
- Surface lifetime survives producer exit.
- No descriptor leaks detected.
- Zero orphan processes.
- Cycle P50: 26206 us.
- Cycle P95: 32154 us.
- Cycle maximum: 36631 us.
- Protected artifacts unchanged.
- No physical device commands executed.

Evidence:
logs/phase39d-1d5c4e4b-authenticated-transfer-guest.log

Remaining security work:
- Independent inspection of live sandboxed producers.
- Cross-process adversarial authentication tests.
- Aggregate shared-memory resource enforcement.
- 100-producer stress validation.

Next: Phase 39D.1D.5C.4E.4C.

## Phase 39D.1D.5C.4E.4C3 — Independent live sandbox inspection

Status: COMPLETE.

Environment:
- Linux ARM64.
- HVF hardware acceleration.
- 2048 MiB RAM.
- 3 virtual CPUs.

Validation:
- 24 independent sandboxed producers.
- 168 independent inspection check groups.
- Real, effective, saved and filesystem UID/GID: 20001.
- No supplementary groups.
- Zero Linux capabilities.
- NoNewPrivs enabled.
- Seccomp filter mode enabled.
- Independent mount namespaces.
- Only descriptors 0, 1 and 2 before authorization.
- Resource limits verified externally.
- Inspection completed before surface authorization.
- Kernel-supplied PID, UID and GID authenticated.
- 24 sealed Retina surfaces verified.
- 301989888 cumulative bytes transferred.
- 75497472 pixels verified.
- Zero descriptor leaks detected.
- Zero orphan processes.
- Protected artifacts unchanged.

Performance:
- Cycle P50: 29755 us.
- Cycle P95: 33452 us.
- Cycle maximum: 35751 us.

Evidence:
logs/phase39d-1d5c4e4c3-live-inspection-guest.log

Evidence SHA256:
9f3f8e990fccfce415ba00738cff91650fe7958de670eafa8e64bd38d0394131

Remaining:
- Cross-process adversarial authentication.
- Fail-closed supervisor lifecycle.
- Panic-safe child cleanup.
- Aggregate memory enforcement.
- 100-producer stress validation.
- System and compositor integration.

No physical device commands executed.

Next: Phase 39D.1D.5C.4E.4C4.

## Phase 39D.1D.5C.4E.4C4C — ChildGuard validation

Status: COMPLETE.

- Linux ARM64: 15 tests passed.
- Five ChildGuard tests passed.
- Panic unwinding cleanup verified.
- Idempotent cleanup verified.
- No orphan processes.
- Initial environment failure corrected with devtmpfs.
- Rust implementation unchanged.
- Protected artifacts unchanged.
- No physical device commands executed.

Evidence:
logs/phase39d-1d5c4e4c4c-child-guard-fixed.log

SHA256:
770f94bba8da2d21749de73ba0c068409b67496e7704defc09617ac151b5ea99

Next: fail-closed supervisor inspection.

## Phase 39D.1D.5C.4E.4C4D2 — Fail-closed supervisor validation

Status: COMPLETE.

- Linux ARM64, HVF, 2048 MiB RAM, 3 vCPU.
- 24 legitimate isolated producers verified.
- 168 original inspection check groups.
- 24 additional fail-closed inspection markers.
- ChildGuard integrated.
- Kernel PID, UID and GID authenticated.
- 301989888 cumulative bytes transferred.
- 75497472 pixels verified.
- No descriptor leaks detected.
- No orphan processes.
- Protected artifacts unchanged.

Performance:
- P50: 27803 us.
- P95: 28982 us.
- Maximum: 31602 us.

Evidence:
logs/phase39d-1d5c4e4c4d2-fail-closed-guest.log

SHA256:
5f013aa97c9cd139c06fa8dcf709953232c36dd367a59ac71f1e7575fb37c0c3

Remaining:
- Cross-process negative authentication tests.
- Invalid sandbox rejection.
- Timeout and premature exit recovery.
- Aggregate memory enforcement.
- Production integration.

No physical device commands executed.

Next: Phase 39D.1D.5C.4E.4C4E1.

## Phase 39D.1D.5C.4E.4C4E2 — Adversarial authentication

Status: COMPLETE.

Environment:
- Linux ARM64.
- HVF acceleration.
- 2048 MiB RAM.
- 3 vCPU.

Results:
- Six independent isolated producers.
- Incorrect expected PID rejected.
- Incorrect expected UID rejected.
- Incorrect expected GID rejected.
- Three successful recovery sessions.
- Six successful child cleanups.
- 9437184 pixels verified.
- 37748736 accepted surface bytes.
- No descriptor leaks detected.
- No orphan processes.
- Protected artifacts unchanged.

Mixed-session timings:
- P50: 30031 us.
- P95: 36510 us.
- Maximum: 36510 us.

Evidence:
logs/phase39d-1d5c4e4c4e2-adversarial-guest.log

SHA256:
13e04af8b65bcf64c7ee7156d49bce47d8ecb616cdfe5a0e48aab5fb07534881

Limitations:
- Negative tests changed expected peer credentials.
- Defective sandbox rejection remains untested.
- Global deadline remains pending.
- Aggregate memory enforcement remains pending.

No physical device commands executed.

Next: defective sandbox rejection.

## Phase 39D.1D.5C.4E.4C4E3C3 — Defective sandbox rejection

Status: COMPLETE.

Environment:
- Linux ARM64.
- HVF acceleration.
- 2048 MiB RAM.
- 3 vCPU.

Validated:
- Missing seccomp rejected.
- Additional descriptor rejected.
- Incorrect resource limits rejected.
- Three authorizations withheld.
- Three legitimate recovery sessions.
- Six independent children successfully reaped.
- 9437184 pixels verified.
- 37748736 accepted surface bytes.
- No descriptor leaks detected.
- No orphan processes.
- Protected artifacts unchanged.

Mixed-session timings:
- Reported P50: 36586 us.
- P95: 5002518 us.
- Maximum: 5002518 us.
- Maximum includes intentional activation timeout.

Evidence:
logs/phase39d-1d5c4e4c4e3c3-validation.log

SHA256:
5ebd12c038b194b780cabc1416aff3f4743f949386ff9f2eb4e1e5d94af06458

Remaining:
- Incorrect actual UID rejection.
- Incorrect actual GID rejection.
- Missing mount namespace isolation.
- Global deadline.
- Aggregate memory enforcement.
- Production integration.

No physical device commands executed.

Next: Phase 39D.1D.5C.4E.4C4E3D.

## Phase 39D.1D.5C.4E.4C4E3D5

Status: COMPLETE.

- Incorrect actual UID rejected.
- Incorrect actual GID rejected.
- Shared mount namespace rejected.
- Six independent sessions.
- Three authorizations withheld.
- Three successful recovery sessions.
- 37748736 accepted surface bytes.
- 9437184 verified pixels.
- No descriptor leaks detected.
- No orphan processes.
- Protected artifacts unchanged.
- Reported P50: 29299 us.
- P95: 33892 us.
- Maximum: 33892 us.

Evidence: logs/phase39d-1d5c4e4c4e3d5-identity-guest.log
SHA256: ebfff42216b1135de1a3b8b46db49ba9598d84ec7a99c40b25497a1eaf27715d

Note: guest init retains an older phase marker.
The host validation completed successfully.

Next: global session deadline and recovery.
No physical device commands executed.

## Phase 39D.1D.5C.4E.4C4E4C

Status: PASS.

- ARM64 global session deadline validated.
- Six sessions completed within 1000 ms.
- Three identity violations rejected.
- Three legitimate producers recovered successfully.
- 37748736 surface bytes verified.
- 9437184 pixels verified.
- Maximum measured deadline elapsed: 32991 us.
- No descriptor leaks or orphan processes detected.
- Protected artifacts preserved.
- No physical device commands executed.
- Blocking kernel calls and bounded cleanup remain
  pending production hardening.

Evidence:
logs/phase39d-4e4c-deadline-validation.log

## Phase 4E4I Recovery Validation

Status: PASS.

- Eight ARM64 sessions validated.
- Four fault scenarios detected.
- Three controlled timeouts.
- One premature exit detected.
- Four legitimate application recoveries.
- Eight child processes collected.
- 50331648 accepted surface bytes.
- 12582912 verified pixels.
- No failed surfaces accepted.
- No descriptor leaks or orphan processes detected.
- Maximum observed cleanup: 2152 us.
- Maximum observed timeout: 1002468 us.
- Protected artifacts preserved.
- No physical device commands executed.

Evidence:
logs/phase39d-4e4i-recovery-validation.log

SHA256:
2e2b5b95cb72df1f08b2f59a1efd2cfc539ea35393ff5482acaa8ebe60b27147

Remaining limitations:
- Cleanup is not strictly time-bounded.
- Cumulative memory enforcement is pending.
- Production application integration is pending.


## Phase 4E5B — Memory budget
- Host tests: 20/20 passed.
- ARM64 guest tests: 20/20 passed.
- Clippy: clean.
- Global graphics budget: 96 MiB.
- Per-application budget: 24 MiB.
- Maximum reservation: 12 MiB.
- RAII and concurrent accounting validated.
- Protected artifacts unchanged.
- Physical memory enforcement pending.
- No device commands executed.


## Phase 4E5C.2 — Budgeted surfaces
- Status: PASS.
- Host tests: 8/8 passed.
- ARM64 tests: 14/14 passed.
- Eight simultaneous sealed memfd surfaces.
- Global logical budget: 96 MiB.
- Per-application logical budget: 24 MiB.
- Overflow rejection validated.
- Automatic RAII release validated.
- Pixel integrity validated.
- No orphan processes detected.
- Protected artifacts unchanged.
- Authenticated receiver integration pending.
- Physical memory enforcement pending.
- Pixel-copy accounting pending.
- No physical device commands executed.
- Evidence: logs/phase39d-4e5c2-surface-validation.log


## Phase 4E5C.3B — Authenticated budgeted surfaces
- Status: PASS.
- Host tests: 8/8 passed.
- ARM64 tests: 22/22 passed.
- Production unsafe code remains forbidden.
- Eight authenticated reception tests passed.
- Wrong PID, UID and GID rejected.
- Failed reception releases memory reservation.
- Exhausted budgets preserve pending packets.
- No orphan processes detected.
- Protected artifacts unchanged.
- Independent process integration pending.
- Physical memory enforcement pending.
- No physical device commands executed.
- Evidence: logs/phase39d-4e5c3b-authenticated-validation.log


## Phase 4E5C.3C.3 — Preauthorized surfaces
- Status: PASS.
- Host tests: 8/8 passed.
- ARM64 tests: 29/29 passed.
- Previous regression tests: 22/22.
- New preauthorization tests: 7/7.
- Existing permits are consumed exactly once.
- No double accounting detected.
- App and global limits verified.
- Failed reception releases reservations.
- Cancellation releases reservations.
- No orphan processes detected.
- Protected artifacts unchanged.
- Production supervisor integration pending.
- Physical memory enforcement pending.
- No physical device commands executed.
- Evidence: logs/phase39d-4e5c3c3-preauthorized-validation.log


## Phase 4E5C.3C.5 — Budgeted supervisor validation
- Status: PASS (retrospective validation).
- External validator marker errors corrected.
- Independent sessions: 12/12.
- Controlled faults: 6/6.
- Successful recoveries: 6/6.
- Valid surfaces: 6.
- Validated bytes: 75497472.
- Validated pixels: 18874368.
- Peak logical budget: 96 MiB.
- Final reservations: zero.
- No descriptor leaks or orphan processes.
- Protected artifacts unchanged.
- Physical memory enforcement pending.
- Concurrent reservation lifetime hardening pending.
- Temporary pixel allocation accounting pending.
- Evidence: logs/phase39d-4e5c3c5-budgeted-validation.log
- Final validation: logs/phase39d-4e5c3c5-final.log


## Phase 4E5D.1 — Cgroup v2 runtime
- Status: PASS.
- Memory controller mounted and enabled.
- memory.max: 64 MiB.
- memory.high: 48 MiB.
- memory.swap.max: zero.
- PSI and memory.peak available.
- Evidence: logs/phase39d-4e5d1-cgroup-probe.log


## Phase 4E5D.2 — Process memory accounting
- Status: PASS.
- Four progressive allocation stages.
- Anonymous memory: 32 MiB.
- Producer assigned before allocation.
- Supervisor remains outside application cgroup.
- Final accounted bytes: 294912.
- No OOM events or orphan processes.
- Protected artifacts unchanged.
- Physical iPad validation pending.
- Evidence: logs/phase39d-4e5d2-cgroup-accounting.log


## Phase 4E5D.3C — Graphics cgroup accounting

- Status: PASS, ARM64 QEMU HVF.
- Guest RAM: 2048 MiB; 3 vCPUs.
- Application memory.max: 64 MiB.
- Application memory.high: 48 MiB.
- Swap disabled for application.
- Graphics surface: 12582912 bytes.
- Verified pixels: 3145728.
- Peak cgroup memory: 25427968 bytes.
- Memory after producer exit: 12840960 bytes.
- Shared memory after producer exit: 12582912 bytes.
- Shared memory after surface release: 0.
- Residual cgroup memory: 258048 bytes.
- Session duration: 39165 us.
- No OOM events, orphan processes or descriptor leaks detected.
- Final logical memory budget: 0.
- Cgroup successfully removed.
- Protected artifacts unchanged.
- Producer attached before graphics authorization, but after sandbox startup.
- Supervisor pixel copies are outside the application cgroup.
- Next: isolated cgroup OOM enforcement.
- No physical device commands executed.

## 39B runtime evidence and 4E5D5A audit

Archived the earlier diskless guest run in logs/phase39b-arm64-runtime.txt. See validation/phase39b-linux-arm64.md. Rechecked the later 39D state before continuing. scripts/phase39d_memory_audit.py verifies the ten pins, earlier archives and sources, compares R1 guest messages with source and inventories controllers. See logs/phase39d-4e5d5a-memory-supervisor-audit.log and architecture/MEMORY_SUPERVISOR.md. The two kernel messages identify the same PID. The second kill count remains a counter observation. Next integrate pre-exec resource placement into the existing sandbox.

## 4E5D5B • Rust resource groups

Added repados-sandbox/src/resources.rs and resources/linux.rs. Existing MemoryBudget remains authoritative for graphical reservations. Readback, bounded counters, exclusive fixed slots, pre-exec self placement and peer verification run inside Linux. No third-party dependencies added. Format and ARM64 Clippy exposed historical example and libc length warnings. A source backup was taken under build/phase39d-4e5d5/source-before before mechanical changes. The compiler caught an owned PathBuf move in process_probe and it was corrected. Check run logs/2026-12-28T18-22-01.913710+00-00-phase4e5d5b-check9-ea63975d.log.

The first guest timed out trying to drain before waiting on a killed process tree. Split signalling and final removal, then explicitly reaped the adopted descendant. logs/2026-12-28T18-23-50.508450+00-00-phase4e5d5b-arm64-v2-e5c93f02.log records 119 ARM64 tests. Grouped OOM yielded two increments per PID and the one-task control with grouping disabled yielded one. A 48 MiB high limit generated 275 high events and no OOM before the three-second experimental timeout. This supports a throttling explanation without proving the original timeout's cause. All production limits keep grouping enabled and memory.high=max. Next integrate the budgeted graphics supervisor.


## 4E5D5C.2B.3 — Managed lifecycle validation

PASS: 126 ARM64 tests and 24 host tests. Four managed lifecycle tests passed. All ten protected artifacts preserved.

Evidence: logs/phase39d-4e5d5c2b3-managed-lifecycle.log

Next: 4E5D5C.2B.4 deferred cleanup, descendant ownership and bounded recovery.

Production launch remains disabled. No physical device commands executed.

## 2026-12-29 • 4E5D5C.2B.4A PASS (historical verification)

Reviewed logs/phase39d-4e5d5c2b4a-deferred-cleanup.log (24 host, 20+41+29+40 ARM64, RESOURCE_GUEST_CLEAN groups_removed children_reaped, PHASE4E5D5C2B4A_REGRESSION_PASS). Fresh phase39c_integrated.verify passed ten pins in logs/2026-12-29T07-26-54.681826+00-00-b4b-pins-e7b82343.log. Existing untracked project and modified upstream/ipad-nixos preserved. The single worker retries forever before dequeuing again and exposes no retry state. Next test 4B with blocked group removal. Production disabled, no device commands.

## 2026-12-29 • 4E5D5C.2B.4B PASS (diagnostic worker)

Changed system/repados-sandbox/src/cleanup_worker.rs. One waiting submission, up to three exclusive active slots ordered by due time, 25 ms cooperative attempts and 100 ms retry delay. Ticket exposes last error and attempt count. Real nested cgroup prevented removal after reap through three retries. Verified exclusive quarantine, unrelated completion, healthy membership, FD baseline, eventual recovery, expired deadline and deterministic full/disconnected submission with retained owners. Worker holds no graphical permits. Kernel calls themselves have no hard real-time bound.
sh scripts/phase39d_resources.sh passed format, strict Clippy, cross-build and 53 host tests (24 sandbox). python3 -B scripts/phase39d_memory.py 2048 passed ARM64_TESTS 132 [20,41,29,42], RESOURCE_GUEST_CLEAN groups_removed children_reaped. PRESERVATION_OK before and after (10 pins). Logs logs/2026-12-29T07-27-54.617478+00-00-b4b-check-7dd72ee3.log and logs/2026-12-29T07-28-05.674804+00-00-b4b-arm-3c62c8cc.log. Earlier inventory grep had no filename match (logs/*b4b-locate-*.log), resolved via scripts/phase39d_memory.py. Next 4C shutdown and descendant ownership. Gate closed. No device commands.

## 2026-12-29 • 4E5D5C.2B.4C PASS (trusted diagnostic trees)

Changed system/repados-sandbox/src/{cleanup_worker,supervisor}.rs and scripts/phase39d/child_guard_sleep.c. Admission and close serialize, shutdown drains accepted jobs, timeout retains the handle and quarantined owner for retry. Explicit shutdown is required for confirmation. Dropping the owner detaches the retry thread. Only trusted helpers that retain their private process group under a subreaper qualify for tree mode. No arbitrary tree guarantee. Eight submit/close races, shutdown timeout/retry, abandoned ticket with three generations and healthy peer passed.
sh scripts/phase39d_resources.sh and python3 -B scripts/phase39d_memory.py 2048 passed strict checks, 53 host and ARM64_TESTS 134 [20,41,29,44], TREE_REAPED, RESOURCE_GUEST_CLEAN groups_removed children_reaped, ten pins PRESERVATION_OK before/after. Evidence logs/2026-12-29T07-29-11.724021+00-00-b4c-suite-3548771b.log. No device commands. Next 2C bind display plan to resource policy and check live limits before authorization. Production gate closed.

## 2026-12-29 • 4E5D5C.2C PASS (trusted guest launch)

Changed system/repados-sandbox/src/{lib,supervisor,resources/linux}.rs, examples/graphics_resource_supervisor.rs and scripts/{phase39d_memory.py,phase39d/init_resources.c}. Display plan selects a 64 MiB ceiling and capped task count. Trusted fixtures use pre-exec self placement and live readback before authorization. Altered pids.max fails closed. Generic diagnostic Group::verify remains membership-only for the deliberate OOM grouping control. Existing MemoryBudget is authoritative. Fixed helpers install their own isolation and graphics seccomp. This does not authorize untrusted executable loading. Production stays disabled.
sh scripts/phase39d_resources.sh and python3 -B scripts/phase39d_memory.py 2048 passed strict checks, 54 host tests and ARM64_TESTS 136 [20,41,29,46], 12 graphics cycles, BUDGET_SUPERVISOR_PASS, RESOURCE_GUEST_CLEAN groups_removed children_reaped, ten pins PRESERVATION_OK before/after. logs/2026-12-29T07-30-22.854232+00-00-2c-suite-44087a75.log. No device commands. Next 2D malformed packet and deferred graphics cleanup.

## 2026-12-29 • 4E5D5C.2D PASS (single-policy guest graphics)

Changed system/repados-sandbox/src/{lib,cleanup_worker}.rs, examples/{graphics_inspected_producer,graphics_resource_supervisor}.rs and scripts/phase39d_memory.py. Diagnostic worker now owns deferred graphics cleanup. A second authenticated descriptor packet was rejected at end of stream in cycle 12. Cycle 13 validated all pixels. Fourteen sessions, seven faults, seven successes. Wrong credentials and malformed descriptors also tested by surface suites. BUDGET_FINAL_EMPTY, BUDGET_PEAK_BYTES 100663296, RECOVERY_NO_DESCRIPTOR_LEAKS, RECOVERY_NO_CHILDREN_LEFT. No production launch or device commands.
sh scripts/phase39d_resources.sh and python3 -B scripts/phase39d_memory.py 2048 passed strict checks, 54 host tests, ARM64_TESTS 136 [20,41,29,46], RESOURCE_GUEST_CLEAN groups_removed children_reaped, ten pins PRESERVATION_OK before/after. logs/2026-12-29T07-31-14.290395+00-00-2d-suite-16e3c196.log. Next 2E run a healthy frame during failed cleanup. Only one registered security identity exists. Sequential recovery and separate app budget tests do not establish concurrent cross-identity isolation.

## 2026-12-29 • 4E5D5C.2E PARTIAL

Changed system/repados-sandbox/src/supervisor.rs, examples/{graphics_resource_supervisor,resource_validation}.rs and scripts/phase39d_memory.py. First run logs/2026-12-29T07-32-03.808988+00-00-2e-suite-24ce28c4.log failed the historical descendant SIGKILL assertion. Task count alone did not establish completed exec. Exact cause unconfirmed. Now wait for /bin/sleep in the group and reap that PID with WNOHANG and a deadline. Original signal assertion retained.
sh scripts/phase39d_resources.sh and python3 -B scripts/phase39d_memory.py 2048 passed strict checks, 54 host tests and 136 ARM64 tests. TREE_WAIT pid=312 status=9, FRAME_DURING_STALL_OK, FRAME_DURING_QUARANTINE_OK, QUARANTINE_RECOVERED, RESOURCE_GUEST_CLEAN groups_removed children_reaped and ten pins PRESERVATION_OK. logs/2026-12-29T07-32-35.063063+00-00-2e-recheck-a525cd33.log. Stalled fixture has no channel. Queue saturation and OOM are independently tested. Cross-identity service remains unverified. Next integrate registered lifecycle bookkeeping into this diagnostic while preserving the launch gate. No device commands.

## 2026-12-29 • 4E5D5C.3 PARTIAL (guest integration only)

Added system/repados-app-manager/src/process/guest.rs, feature in Cargo.toml and process.rs. Updated system/repados-sandbox/{Cargo.toml,Cargo.lock,examples/graphics_resource_supervisor.rs} and scripts/{phase39d_resources.sh,phase39d_memory.py,phase39d/init_resources.c}. Only existing local dev dependencies added. Manager exclusively borrows the registry while owning the managed child or cleanup ticket. Full submissions preserve ownership and failed polls remain Stopping. Terminal states derive from actual session results. No public production launch added. Abandoning a session can leave the registry nonterminal, so this API is diagnostic only. Logs/*b4b-lifecycle-edit* and *b4b-guest-api* record missing subdirectory and wrong format path, corrected by explicit directory creation and crate formatting.
sh scripts/phase39d_resources.sh and python3 -B scripts/phase39d_memory.py 2048 passed strict checks, 104 host tests, ARM64_TESTS 136 plus MANAGER_GUEST_TESTS 2. Seven Failed and seven Stopped outcomes, PRODUCTION_LAUNCH_REMAINS_DISABLED, RESOURCE_GUEST_CLEAN groups_removed children_reaped, ten pins PRESERVATION_OK before/after. logs/2026-12-29T07-34-27.239535+00-00-manager-suite-25246b3e.log. No device commands. Next remove full-frame scratch allocations on the authenticated receive path and repeat both guest memory profiles.

## 2026-12-29 • 4E5D5D PARTIAL (memory and tree regression)

Changed system/repados-{surface-linux,budgeted-surface}/src/linux.rs and system/repados-sandbox/{src/cleanup_worker.rs,src/supervisor.rs,examples/graphics_resource_supervisor.rs,examples/resource_validation.rs}. Receive and pattern checks stream verified sealed pixels with 16 KiB scratch and explicit tail checks. Completed owners rejected on resubmission. First 1024 MiB run returned ECHILD despite confirmed exec in logs/2026-12-29T07-35-42.146637+00-00-memory-dual-b5820b7f.log. Parent was also waiting and could reap before dying. Removed competing wait, retained SIGKILL checks.
sh scripts/phase39d_resources.sh and python3 -B scripts/phase39d_memory.py 2048 1024 passed 104 host tests and 138+2 ARM64 per profile, TREE_WAIT status=9, RESOURCE_GUEST_CLEAN groups_removed children_reaped, ten pins PRESERVATION_OK. logs/2026-12-29T07-36-27.525608+00-00-memory-dual-recheck-c0fc8145.log. 48 MiB high recorded 257/258 events with timeout and zero kills. Grouped 64 MiB limits produced two kill counts per single reaped victim. No measured supervisor RSS decrease (24748 KiB). No device commands. Next exercise budgeted offscreen composition.

## 2026-12-29 • 4E5D5D PARTIAL (offscreen compositor)

Changed system/repados-budgeted-surface/src/lib.rs, system/repados-sandbox/{Cargo.toml,Cargo.lock,examples/graphics_resource_supervisor.rs} and scripts/phase39d_memory.py. One ledger holds the source, app staging and separate compositor canvas (36 MiB total). Real Snapshots::commit verifies focus, owner, damage and pixels, then destroys the surface. This exercises the guest example only. The Alpha UI and framebuffer remain separate. Existing local compositor added as a development dependency.
sh scripts/phase39d_resources.sh and python3 -B scripts/phase39d_memory.py 2048 1024 passed 105 host tests, ARM64_TESTS 141 [20,42,30,47,2] per profile, COMPOSITOR_FRAME_OK on every successful session, RESOURCE_GUEST_CLEAN groups_removed children_reaped and ten pins PRESERVATION_OK. logs/2026-12-29T07-37-35.572616+00-00-composition-dual-7515891c.log. Supervisor wait4 peak 25608/25612 KiB, including child activity. No device commands. Next stress repeated sessions and reject zero-length authenticated packets before EOF.

## 2026-12-29 • 4E5D6 PARTIAL (bounded stress)

Changed system/repados-surface-linux/src/{receiver,authentication_tests}.rs, system/repados-sandbox/examples/graphics_resource_supervisor.rs and scripts/{phase39d/init_resources.c,phase39d_memory.py}. A zero-length packet with credentials is malformed, not EOF. Regression checks subsequent valid transfer and genuine disconnect. Added round-level descriptor, thread and RSS observations. Updated docs/architecture/MEMORY_SUPERVISOR.md with the diagnostic boundary and commands.
sh scripts/phase39d_resources.sh and python3 -B scripts/phase39d_memory.py 2048 1024 passed 105 host tests and ARM64_TESTS 142 [20,43,30,47,2] per guest. GRAPHICS_STRESS_OK rounds=4 sessions=56 each, four FDs and one thread at each boundary, RESOURCE_GUEST_CLEAN groups_removed children_reaped and ten pins PRESERVATION_OK. logs/2026-12-29T07-38-32.861810+00-00-stress-dual-2148ba04.log. RSS rose 1448 to 1920 KiB and 1444 to 1912 KiB. No leak-free inference. No device commands. Next extend to eight rounds with anonymous, file, map and rollup evidence. Keep diagnostic exports behind explicit guest feature.

## 2026-12-29 • 4E5D6 PARTIAL (extended stress)

Updated system/repados-sandbox/{Cargo.toml,src/lib.rs,examples/graphics_resource_supervisor.rs} and scripts/{phase39d_resources.sh,phase39d_memory.py}. Default sandbox builds no longer export the guest-only interface. Recorded memory maps, anonymous, data, file and smaps rollup after every round. sh scripts/phase39d_resources.sh and python3 -B scripts/phase39d_memory.py 2048 1024 passed 105 host tests, ARM64_TESTS 142 per guest and GRAPHICS_STRESS_OK rounds=8 sessions=112 per guest. RESOURCE_GUEST_CLEAN groups_removed children_reaped and ten pins PRESERVATION_OK. logs/2026-12-29T07-39-52.134841+00-00-stress-extended-e6e99db9.log. Anonymous memory rose 856 to 1836 KiB and 860 to 1840 KiB. Mapping count also grew. Investigate inspection churn before attributing cause. No device commands.

## 2026-12-29 • 4E5D6 PARTIAL (inspection allocation experiment)

Updated system/repados-sandbox/examples/graphics_resource_supervisor.rs to bound status reads to 16 KiB, reuse the inspection buffer and cap sleep backoff at 16 ms under the existing deadline. sh scripts/phase39d_resources.sh and python3 -B scripts/phase39d_memory.py 2048 passed 105 host tests, ARM64_TESTS 142, GRAPHICS_STRESS_OK rounds=8 sessions=112 and RESOURCE_GUEST_CLEAN groups_removed children_reaped, ten pins PRESERVATION_OK. logs/2026-12-29T07-41-33.896465+00-00-rss-inspection-f61b31ed.log. Stalled pre-sandbox inspections used 51–53 checks. Anonymous memory rose 628 to 1436 KiB. No device commands. Next reduce counter reads while draining and compare both profiles.

## 2026-12-29 • 4E5D6 PARTIAL and 4E5D5C.2E open

Latest complete phase remains 4E5D5C.2D in the diagnostic scope. Follow-on integration is experimental. Changed system/repados-sandbox/src/resources/linux.rs to read population and pids.current on drain retries. A complete usage snapshot and deadline check still precede removal. No release build or production launch change.

Final commands were sh scripts/phase39d_resources.sh and python3 -B scripts/phase39d_memory.py 2048 1024. Formatting, frozen offline builds, strict host and ARM64 Clippy and 105 host tests passed. Each isolated HVF guest passed ARM64_TESTS 142 [20,43,30,47,2] and GRAPHICS_STRESS_OK rounds=8 sessions=112. Each recorded 56 successful offscreen commits, 56 expected faults, 112 clean resource groups, eight empty final budgets and RESOURCE_GUEST_CLEAN groups_removed children_reaped. All ten pins verified before and after. PRODUCTION_LAUNCH_REMAINS_DISABLED. No device commands executed.

* Final raw log logs/2026-12-29T07-42-39.440543+00-00-drain-final-af96b712.log
* Comparison logs/2026-12-29T07-44-07.894676+00-00-b4b-metrics-533501c2.log
* Profiler inventory logs/2026-12-29T07-44-13.926713+00-00-b4b-profilers-bf293e76.log

Four descriptors and one thread remained at all 16 round boundaries. On each profile RSS grew from 1092 to 2000 KiB, anonymous pages from 492 to 1400 KiB and mappings from 17 to 27. The final footprint is below the earlier run, but memory growth remains unexplained. No proof of a leak or of steady state. No approved guest heap profiler found. No third-party downloads or new unsafe allocator hooks used.

Next isolate retention in 4E5D6 with matched successful-only and failure-only guest workloads, then distinguish allocator retention from live ownership with approved guest allocation instrumentation. For 4E5D5C.2E the current security allowlist and one-active-app architecture provide no second approved graphical principal. A stalled trusted fixture is not another authorized app. Queue saturation and pressure are still separate probes. Resolve concurrent authorization and recovery of abandoned manager sessions before advancing the production integration audit. 39D full audit, 39E and 39F remain gated. See docs/architecture/MEMORY_SUPERVISOR.md. Alpha r1 preserved.

## 2026-12-29 RMC.1B — PARTIAL

Added local preservation and signature checks in logs/rmc1b/ and wrote logs/repados-rmc-1b-browser-compatibility.log. Google Stable ARM64 159.0.8154.112-1 signed repository chain verified after DNS retry and verifier syntax correction. Bundled Widevine confirmed from listing and manifest. Browser contains later ARM instructions with unresolved dispatch requirements. No installation, guest changes, device access or playback. All 16 checks passed before and after (logs/*rmc1b-before-5596b63d.log and logs/*rmc1b-after-6d7bf677.log). Other evidence in logs/*-rmc1b-*.log. Next use isolated Debian 13 ARM64 TCG cortex-a53 and HVF control as detailed in report. Keep proprietary downloads local.

### 2026-12-29 RMC | Comprobaciones independientes de integración

Añadí scripts/rmc-integration.py, scripts/rmc-integration-test.py y docs/RMC_INTEGRATION.md. Fuentes revisadas y cuatro pruebas sintéticas correctas. macOS rechazado como se esperaba por el sondeo de invitado (salida 2). Registros en logs/2026-12-29T12-51-15.116971+00-00-rmc-integration-source-d1e06edc.log, logs/2026-12-29T12-51-23.073248+00-00-rmc-integration-tests-979f8707.log y logs/2026-12-29T12-51-23.147822+00-00-rmc-integration-host-guard-0407cbe5.log. Próximo paso, ejecutar guest dentro de una sesión Weston sin privilegios en Debian ARM64. RMC.3B–4B siguen pendientes.

## 2026-12-29 RMC.2B–2D offline media preparation

Added research/multimedia/fixtures.py, bench.py, measure.js, summary.py, two test suites and guest instructions. FFmpeg 9.1 generated two ten-minute synthetic 30 fps AVC High/AAC-LC clips under logs/rmc-media/ and decoded both without errors. Fixed an initial two-frame B-frame overrun and verified repeatable short fixture hashes. Four local HTTP and assessment tests passed after sandbox loopback retry, plus two summary tests. Evidence in logs/*-rmc2-media-full-0c78bdcc.log, logs/*-rmc2-media-decode-0a00a1e1.log, logs/*-rmc2-media-unit-b455378b.log, logs/*-rmc2-media-summary-c14d9269.log and logs/*-rmc2-media-repeat-2e4722b9.log. Failures retained in logs/*-rmc2-media-smoke-1b76e118.log and logs/*-rmc2-media-unit-5f208658.log. Next run the probes in a new disposable ARM64 guest via the read-only media directory and inspect the JSONL records. Host tests establish no browser, licensed playback or J81 results.

## 2026-12-30 RMC.1B refresh — PARTIAL

Updated logs/repados-rmc-1b-browser-compatibility.log and added logs/rmc1b/refresh/elf.py. Initial DNS failure recovered. Reverified Google's signed index, existing deb and Debian ISO. Ten non-CDM ELFs are AArch64 with strong GLIBC needs through 2.25. All 16 hashes identical before and after. See logs/*rmc1b-refresh-*.log. No existing guest access during refresh beyond local logs and file metadata.

Prior autonomous work added automation/ session checkpoints, local hourly launchd job, guest scripts and payload. Remote schedule paused after missing project access. Local job skipped a busy coordinator (logs/*scheduled-dc495f38.log). Full unattended run unverified. RMC.2A passed after installer retries (logs/*rmc2a-close-d44b8f33.log). RMC.2B guest package installation succeeded (logs/*e6f39f94.log). Next verify clean provisioned base shutdown before isolated TCG and HVF browser probes. Exact mandatory browser ISA and streaming remain unknown.

## 2026-12-30 Multimedia Alpha 1 / RMC.2B

Opened an active goal through offline RMC.4B. Rechecked 16 pins (logs/*alpha1-before-728baa4f.log). REA's ELF provider rejected AArch64 (logs/alpha1-rea.log), so used LLVM and checked Orchard J81 (logs/*alpha1-llvm*, logs/*alpha1-guest-check*). New alpha1base failed DNS and powered down. New alpha1net installed the signed package and dependencies (logs/*alpha1-install-alpha1net-702e3cb1.log) and shut down before starting separate offline children. Added automation/probe.py and automation/guest/probe.sh for renderer sandbox checks and media sampling. Next inspect TCG and HVF output.

RMC.2B passed (logs/*alpha1-session-d498f772.log, logs/*alpha1-probe-tcg-5669aee6.log, logs/*alpha1-probe-hvf-2d05bcfe.log). Chrome 159 non-root renderer Seccomp 2 and NoNewPrivs 1 on both models. AVC/AAC signal and Widevine EME access on 8-second tests. TCG lacks atomics and asimddp. No real playback license or physical output. Weston headless lacks wl_seat and XRGB check failed. RMC.2C full runs started in logs/*alpha1-full-hvf-cfbfdac6.log and logs/*alpha1-full-tcg-0bc3d024.log. Do not duplicate. Next summarize completed logs via research/multimedia/summary.py, diagnose Wayland and power down new test VMs.

## 2026-12-30 / 31 — Multimedia Alpha 1

Built shell/multimedia, the static Rust supervisor, a private lab ISO, disposable VM options, virtual input tooling, authorized EME test, signed-inventory checks and the J81 Cinema diagnostics feature. On cinema2 the first socket bind failed in the sandbox. Approved local socket access, corrected multitouch sequencing and the wayland-info XR24 parser, and checked a real virtual seat. Screen evidence in logs/rmc2a-vm/cinema2/{home,video}.png. Recovery and protocol logs end 417df393 and ae88da03. The Shaka sample passed in HVF and TCG (d203a2f4 and 2adab2e1) after fixing quoting and a temporary-profile shutdown race. No commercial accounts. See docs/validation/multimedia-alpha1.md.

Rechecked all pins (fb586568). Both earlier long-run handles were absent with no readers on the lab FIFOs (4892a552). Measured completed 480p clips without promoting interrupted parent runs (943fb860, e29ed421). Resumed 720p only in new overlays resumetcg and resumehvf. New analysis and failure tests in research/multimedia/clip_report.py and test_clip_report.py (f5bfba4a). The first session wrapper lacked a TTY, replaced by session2c-5a32472f. New J81 R2 checks active touchscreen and ALSA playback node names. Native tests, isolated build, private assembly and verification via automation/build-diagnostic.sh (034e9846). No prior image modified.

Fetched remaining pinned Orchard headers after an HTTP 429. Verified the J81 DTS in isolation (4c86cda2). Created new kernelprep and offline kbuild1 overlays with no passthrough. Matched tarball sources to direct pinned J81 and Air 2 DTS hashes (c48ac2c4). Reviewed Kbuild inputs. Compiled seven AArch64 objects with PCI, internal storage drivers and swap excluded (56596b13), started separate Image and modules link (9fa70136). No device use or transfer. Next check full kernel link, sample results, and remaining gates.

## 2026-12-31 · RAM multimedia C2–C4

Reconciled the C1 and B-R4 scripts and both images in offline ramstage1 (Debian 6.12.117+deb13-arm64, 1966 MiB, no swap). Logs in logs/ and ~/Desktop/RePadOS-Logs/ with matching phase names. See 3B7D-Audit-99f97430 and Reconcile-f37a0e97. The earlier Desktop C2-20261231-141221 generator counted a substring also present in the completion marker. Extracted the reviewed session into vm/ram-weston.sh. Added scripts/ram-session.py with an exact-line split of pinned C1, private PID and mount namespaces, timeout, pre/post hashes and a 64 MiB recovery tolerance. Temporary changes only in the overlay. No rebuild or device operations.

- C2-R1-deef3f44 passed Weston but the outer check exited 1 on pre-existing Debian audio processes (Inspect5-efa376bf). Switched to PID comparison across the run. C3-R1-d605fd59 repeated C2 with a second connection after 15 seconds, UID 1000, headless Pixman kiosk 1024×768, compositor/shm/xdg/output globals and Weston PSS 17879 KiB.
- vm/ram-chrome.sh used a fresh profile and native Ozone. After RAM-C3 title, surface 3 attached buffer 25, committed and received presented feedback 21. Readiness poll 1.01 s, 1116 MiB available. Renderer status showed nested NSpid, zero effective capabilities, NoNewPrivs 1 and Seccomp 2. Guest test SHA256 1194a10acd205d7ce3a597661d73e860acaa746134bf870e293371285d6087d8.
- vm/ram-pipewire.sh and ram-audio.sh used the verified 720 fixture as audio only. C4-R1-5563ec7b failed at pactl set-default-sink ram (unsupported). Added WirePlumber for policy. C4-R2-16aba6e6 passed with 10370 nonzero mono samples, 48 kHz, sampled pw-top ERR 0, no RTKit and no reliable latency measurement. 1058 MiB available with Chrome, 1827564 to 1836004 KiB before/after. Guest test SHA256 7e1b0de7f46ad0314ca3564209a3c967493abeb3c84c3fcfce4073798cd14827. Both passing runs recovered memory with zero extra OOM kills, matching PIDs, 10 protected pins and both image digests intact.
- Verified both media hashes on build/rmc2a-payload-v3.iso (MediaPins-3bb51567, uppercase ISO names explained MediaCheck-0c49f1db). Cinema ISO lacked 480p and the running QEMU lacked QMP. Cleanly shut down ramstage1 (3B7E-A-Shutdown-c5c329e8). First child rammedia1 stalled at UEFI (Inspect10-4a5236e7 serial timeout, Stall-be32c1f3). Discard as a boot source even though QEMU returned zero on SIGTERM. Boot2-2f513641 used a separate child with no early input. Added vm/ram-video.html and ram-video.sh for the next 480p smoke test.

rammedia2 reached automatic login. The new runner targets that offline HVF overlay, checks the selected read-only media digest and uses Chrome video frame callbacks, playback quality, Wayland feedback, an audio monitor, CPU ticks, available memory and OOM counters. Smoke1-5dfab5fc failed on zero detected samples in the short capture. Extended capture by four seconds to include additional pulses. Smoke2-99ac0604 completed playback at 14/365 dropped (3.84%). Added a separate performance exit gate. Smoke3-34e9b29d tried native dimensions at 23/364 (6.32%). Restored full-screen display. Smoke4-339de9f5 with a 15 ms Weston repaint window dropped 5/365 (1.37%). Smoke5-103cb854 at 16 ms dropped 4/365 (1.096%) with 357 video callbacks, 363 Wayland presentations, 20835 nonzero samples, 14.32% guest-wide busy CPU over the sampled interval and no waiting events after startup. All exceed the 1% gate. A Wayland presentation may include browser UI. Neither the callbacks nor the audio sample count establish lip sync.

Smoke6-f1a4abf3 allowed default Chrome graphics selection and dropped 6/365 (1.64%), exit 1 despite a successful playback process. Restored the Smoke5 software path. Bounded tuning stopped at the missed 1% gate. Updated PROJECT_STATE.md with the active guest, hashes, evidence and next timing diagnostic. Long mode is implemented but untested and cannot independently certify synchronization. No 720p performance run or network, DRM or hardware access.
