# RePadOS Native Applications

See [Alpha graphics](ALPHA.md) for the separate host session and current validation boundary. The original interface below remains available.

Platform target: RePadOS v0.1.6

## First application

ID: org.repados.system
Binary: repados-system
Version: 0.1.0
Language: Rust

## Transport

- Private Unix socket pairs.
- Child receives connected descriptors through stdin/stdout.
- Protocol: RPAD v1.
- No filesystem socket listener.

## Current functionality

- Independent executable.
- Independent process identity.
- IPC handshake.
- Application Registry status query.
- Invalid response detection.
- Server disconnection handling.

## Current restrictions

- Host-only process execution tests.
- Production launching remains disabled.
- No direct framebuffer or input-device access in application code.
- No hardware commands.
- No internal storage access.
- No charging writes.

## Remaining production work

- Application readiness and Running state handshake.
- Executable integrity verification.
- Linux process isolation and resource limits.
- Shared graphics surfaces.
- Compositor integration.
- Input event forwarding.
- Native diagnostics UI.
- Physical ARM64 Linux runtime validation.
