#![forbid(unsafe_code)]

use repados_protocol::{Frame, MessageKind};
use std::io::{self, Read, Write};

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn send(writer: &mut impl Write, kind: MessageKind, id: u32, payload: &[u8]) -> io::Result<()> {
    Frame::new(kind, id, payload.to_vec())?.write_to(writer)?;

    writer.flush()
}

fn run(reader: &mut impl Read, writer: &mut impl Write) -> io::Result<()> {
    send(writer, MessageKind::Hello, 1, b"")?;

    let hello = Frame::read_from(reader)?;

    if hello.kind != MessageKind::HelloAck || hello.request_id != 1 || !hello.payload.is_empty() {
        return Err(invalid("invalid server handshake"));
    }

    send(writer, MessageKind::Status, 2, b"org.repados.system")?;

    let status = Frame::read_from(reader)?;

    if status.kind != MessageKind::Status
        || status.request_id != 2
        || status.payload != b"Registered"
    {
        return Err(invalid("unexpected application state"));
    }

    Ok(())
}

mod diagnostics;
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();

    if args.as_slice() == ["--graphics-sandbox-v1"] {
        #[cfg(all(
            feature = "sandbox-diagnostic",
            target_os = "linux",
            target_arch = "aarch64"
        ))]
        {
            repados_sandbox::enter_system_diagnostic();
            return diagnostics::serve();
        }

        #[cfg(not(all(
            feature = "sandbox-diagnostic",
            target_os = "linux",
            target_arch = "aarch64"
        )))]
        {
            return Err(io::ErrorKind::Unsupported.into());
        }
    }

    if args.as_slice() == ["--graphics-v1"] {
        return diagnostics::serve();
    }
    if let [mode, width, height] = args.as_slice()
        && mode == "--surface-probe"
    {
        let width = width.parse::<u32>().map_err(|_| invalid("invalid width"))?;

        let height = height
            .parse::<u32>()
            .map_err(|_| invalid("invalid height"))?;

        let layout = repados_surface::SurfaceLayout::new(width, height)?;

        return repados_surface::write_test_pattern(&mut io::stdout().lock(), layout);
    }

    if args.as_slice() != ["--ipc-probe"] {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "use --ipc-probe or --surface-probe WIDTH HEIGHT",
        ));
    }

    let mut reader = io::stdin().lock();
    let mut writer = io::stdout().lock();

    run(&mut reader, &mut writer)
}
