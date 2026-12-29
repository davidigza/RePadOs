# 4E5D5A • Application memory supervision

## Evidence before integration

The working tree has no HEAD. The existing roadmap is in AUTONOMOUS_PROGRESS.md. The ROADMAP.md referenced by AUTONOMOUS_GOAL.md is absent. The generic diskless Nix Linux image and the physical J81 kernel have separate security gates. The audit log records the ten pins from phase39c_integrated.verify, release checks, toolchain, kernel configuration, field usage and historical OOM ELF and archive hashes. The two C source digests are preservation checkpoints taken at audit time. No earlier independent C source digest was found.

The original C test forks blocked workers with separate command and reply pipes. The parent places each worker in a dedicated group, verifies membership and sends authorization. Page touches force allocation. A separate healthy child rechecks its 16 MiB pattern. Recovery uses a new group. The original 1500-iteration wait timed out. R1 doubled that bound, added diagnostics and disabled the defective group's 48 MiB high limit. Its serial section shows one bad PID (70), two kernel reports naming PID 70, one wait status 9, peak 67108864, oom=1, oom_kill=2, max=35. Group OOM handling may revisit a victim. Neither event counts nor duplicate lines establish distinct deaths. The host pass and device disclaimer are host records. The guest markers are independently present between boot and powerdown and are backed by source checks. A controlled comparison must vary high and group policy separately and sample progress with monotonic time.

## Integration decision

Keep MemoryBudget and its RAII Reservation as the sole logical ledger (96 MiB global, 24 per app, 12 per frame). SurfacePermit moves into BudgetedSurface alongside the authenticated SealedSurface. Descriptor ownership and permit lifetime must end together after validation. The kernel can keep charges for shmem after producer exit. Track current, peak, anon, file, shmem and kernel separately. File includes shared pages. A supervisor Vec copy is outside the producer group. Never add overlapping counters or require current=0.

Extend repados-sandbox alongside ChildGuard and Deadline. The existing graphics_cgroup_supervisor example extends graphics_deadline_supervisor with budgeted receives but historically moved the producer after sandbox startup. Use a supervisor-owned cgroup2 root, fixed application slots and exclusive creation. Configure limits with readback, open membership before fork and write self membership in the trusted pre-exec hook. Verify the unreaped child before authorizing. Preserve live UID/GID, capability, namespace, descriptor, rlimit, seccomp and authenticated SOCK_SEQPACKET checks. Only trusted static programs may initialize their own sandbox. The application registry production lock stays closed. A verified path alone does not provide immutable executable identity.

## Risks and required tests

Test denied placement, partial setup, unsupported controllers, duplicate groups, memory and PID exhaustion, killed descendants, shared surfaces surviving exit, stale credentials, bad metadata, duplicate descriptors, missing packets, early exit, unresponsive children, permit rollback, cleanup and repeated recovery. A deadline must cover authorization, receipt and exit. Fail closed on missing mandatory controllers. No automatic fallback to uncontained launch. Default high is max. Keep throttling experiments separate. Avoid claiming all guest features on J81. Full production launch still requires immutable executable authorization, a trusted bootstrap and explicit child-tree ownership.

## 2026-12-29 guest integration boundary

The diskless test entry point in scripts/phase39d/init_resources.c runs the resource validation program and graphics_resource_supervisor. Reproduce from the repository root with the existing offline toolchain and mounted artifact volume.

```sh
set -eu
python3 scripts/task_log.py resources-check sh scripts/phase39d_resources.sh
python3 scripts/task_log.py resources-guest python3 -B scripts/phase39d_memory.py 2048 1024
```

The check and guest scripts verify the protected inventory. A mismatch stops the run. The initramfs contains fixed, trusted diagnostic executables. HVF runs the pinned generic Linux kernel on three virtual CPUs without disks or networking. These measurements do not establish device performance or J81 controller support.

### Ownership

* The registry checks the manifest. The test derives a display-only SandboxPlan. Production ProcessManager::launch still rejects the registered app. Only the test supervisor starts the fixture.
* The trusted bootstrap enters an exclusive cgroup before exec, installs its own isolation and waits for authorization. The supervisor inspects the live process, checks membership and limits, and reserves a permit before writing the authorization byte. Only this fixed bootstrap may run before inspection. The allowlisted path cannot provide executable integrity.
* The authenticated packet ties kernel PID, UID and GID to the unreaped child. The receiver takes ownership of all delivered descriptors before rejecting bad packets. It checks seals and visits opaque pixels in chunks of at most 16 KiB. A second packet fails the one-frame session. The source survives producer exit.
* The sealed frame and staging buffer each cost 12 MiB of the 24 MiB app allowance. The offscreen canvas costs a separate 12 MiB in the same 96 MiB ledger. Snapshots::commit checks focus and copies the staged frame. Successful sessions verify damage, compare pixels, destroy the surface and return to Home. The supervisor checks that every permit is returned. The diagnostic canvas is discarded. The Alpha display path is unchanged.
* The 64 MiB memory.max and 8-task limit apply to the producer. Supervisor memory is outside that group. Kernel counters describe physical charges and overlap with logical reservations. Never add file and shmem, or infer unique deaths from oom_kill. The diagnostic compares grouped OOM, an ungrouped single-task control and a separate throttled run.
* A cleanup submission transfers the complete owner or returns it. One queued item and three fixed active slots bound the worker. Earliest due work runs first with 25 ms cooperative deadlines and 100 ms retry delays. A failed removal retains the exclusive directory. Last error and attempt count are available on the ticket. Ticket abandonment does not cancel the work.
* Close admission before shutdown. Keep the worker after a timeout and retry. Explicit shutdown drains work and observes thread completion. A destructor alone does not confirm shutdown. The kernel can delay individual syscalls. Trusted tree diagnostics require a subreaper and a private process group. Arbitrary descendants that change groups are outside this contract.

### Open integration risks

The manager guest session borrows one ProcessManager exclusively. Dropping its lifecycle token prematurely can leave a nonterminal registry entry. Error and panic fallbacks can still execute synchronous ChildGuard cleanup. The guest runs a stalled peer and a single authenticated display identity. It has no second independently authorized graphical application. A new production identity, executable verification mechanism and simultaneous foreground scheduling policy require separate review. The shell still uses its own renderer and the app-manager executable only lists and self-tests its registry. Guest success does not activate either production path.
