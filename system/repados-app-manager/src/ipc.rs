use crate::Registry;
use repados_protocol::{AppId, AppState, Frame, MessageKind};
use std::io;
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub const IO_TIMEOUT: Duration = Duration::from_secs(2);

fn response(request: &Frame, kind: MessageKind, payload: Vec<u8>) -> io::Result<Frame> {
    Frame::new(kind, request.request_id, payload)
}

fn error(request: &Frame, message: &str) -> io::Result<Frame> {
    response(request, MessageKind::Error, message.as_bytes().to_vec())
}

fn state_name(state: AppState) -> &'static str {
    match state {
        AppState::Registered => "Registered",
        AppState::Starting => "Starting",
        AppState::Running => "Running",
        AppState::Background => "Background",
        AppState::Stopping => "Stopping",
        AppState::Stopped => "Stopped",
        AppState::Failed => "Failed",
    }
}

fn handle_request(registry: &Registry, request: &Frame) -> io::Result<Frame> {
    match request.kind {
        MessageKind::Ping if request.payload.is_empty() => {
            response(request, MessageKind::Pong, vec![])
        }

        MessageKind::ListApps if request.payload.is_empty() => {
            let apps = registry
                .list()
                .map(|app| app.manifest().id().as_str())
                .collect::<Vec<_>>()
                .join("\n");

            response(request, MessageKind::ListApps, apps.into_bytes())
        }

        MessageKind::Status => {
            let Ok(value) = std::str::from_utf8(&request.payload) else {
                return error(request, "invalid application id");
            };

            let Ok(id) = AppId::parse(value) else {
                return error(request, "invalid application id");
            };

            let Some(app) = registry.get(&id) else {
                return error(request, "application not registered");
            };

            response(
                request,
                MessageKind::Status,
                state_name(app.state()).as_bytes().to_vec(),
            )
        }

        MessageKind::Launch
        | MessageKind::Stop
        | MessageKind::Foreground
        | MessageKind::Background
        | MessageKind::ReturnHome => error(request, "operation disabled"),

        _ => error(request, "invalid request"),
    }
}

// One handshake and one request per private session.
// No filesystem listener and no production process launch.
pub fn serve_session(registry: &Registry, stream: UnixStream) -> io::Result<()> {
    let mut stream = repados_protocol::deadline::Deadline::new(stream, IO_TIMEOUT)?;

    let hello = Frame::read_from(&mut stream)?;

    if hello.kind != MessageKind::Hello || hello.request_id == 0 || !hello.payload.is_empty() {
        error(&hello, "handshake required")?.write_to(&mut stream)?;

        return Ok(());
    }

    response(&hello, MessageKind::HelloAck, vec![])?.write_to(&mut stream)?;

    let request = Frame::read_from(&mut stream)?;

    if request.request_id == 0 || request.request_id == hello.request_id {
        error(&request, "invalid request id")?.write_to(&mut stream)?;

        return Ok(());
    }

    handle_request(registry, &request)?.write_to(&mut stream)?;

    Ok(())
}
