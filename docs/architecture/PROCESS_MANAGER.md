# RePadOS Process Manager

See [Alpha graphics](ALPHA.md) for the separate host session and current validation boundary. The original interface below remains available.

Version: 0.1.0
Target system: RePadOS v0.1.6

## Design

- Rust standard library.
- No new external dependencies.
- No shell command interpretation.
- Registry-controlled application identities.
- One active application process.
- Explicit lifecycle transitions.
- Child process exit detection.
- Child process cleanup.
- Production launching disabled.

## Lifecycle

Registered -> Starting -> Running
Running -> Background -> Running
Running -> Stopping -> Stopped
Running -> Stopped
Running -> Failed
Starting -> Failed
Stopped -> Starting
Failed -> Starting

## Security boundaries

Application manifests are not operating system sandboxes.
Capabilities are declarative.
Production executable launching is disabled.
Arbitrary executable paths are available only in unit tests.
No hardware device access is introduced.
No internal iPad storage access is introduced.

## Remaining production work implementation

- Executable identity and integrity verification.
- Ownership and permission checks.
- Symlink and path substitution protection.
- Linux process isolation.
- Process group supervision.
- Graceful termination with bounded timeout.
- Unix socket authentication.
- Compositor integration.
- Input focus management.
- Application readiness handshake.
- Resource limits.
- Runtime telemetry.

## Validation

Host-only controlled process tests.
ARM64 Linux musl cross-compilation.
Preserve the validated RePadOS R2 artifact.
No physical device commands.
