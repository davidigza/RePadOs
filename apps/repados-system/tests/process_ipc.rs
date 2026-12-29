#![cfg(unix)]

use repados_app_manager::{Manifest, Registry, ipc::serve_session};

use repados_protocol::{Frame, MessageKind};

use std::{
    io,
    os::fd::OwnedFd,
    os::unix::net::UnixStream,
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

const MANIFEST: &str = include_str!("../../manifests/org.repados.system.app");

struct ChildGuard(Child);

impl ChildGuard {
    fn wait_bounded(&mut self) -> io::Result<ExitStatus> {
        let deadline = Instant::now() + Duration::from_secs(5);

        loop {
            if let Some(status) = self.0.try_wait()? {
                return Ok(status);
            }

            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "application exit timeout",
                ));
            }

            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn registered() -> Registry {
    let mut registry = Registry::new();

    registry
        .register(Manifest::parse(MANIFEST).unwrap())
        .unwrap();

    registry
}

fn start() -> (ChildGuard, UnixStream) {
    let (client, server) = UnixStream::pair().unwrap();

    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();

    client
        .set_write_timeout(Some(Duration::from_secs(2)))
        .unwrap();

    server
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();

    server
        .set_write_timeout(Some(Duration::from_secs(2)))
        .unwrap();

    let input: OwnedFd = client.try_clone().unwrap().into();
    let output: OwnedFd = client.into();

    let child = Command::new(env!("CARGO_BIN_EXE_repados-system"))
        .arg("--ipc-probe")
        .env_clear()
        .stdin(Stdio::from(input))
        .stdout(Stdio::from(output))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    assert_ne!(child.id(), std::process::id());

    (ChildGuard(child), server)
}

#[test]
fn independent_process_ipc() {
    let (mut child, server) = start();

    serve_session(&registered(), server).unwrap();

    let status = child.wait_bounded().unwrap();

    assert!(status.success());
}

#[test]
fn unregistered_app_is_rejected() {
    let (mut child, server) = start();

    serve_session(&Registry::new(), server).unwrap();

    let status = child.wait_bounded().unwrap();

    assert!(!status.success());
}

#[test]
fn invalid_server_handshake_is_rejected() {
    let (mut child, mut server) = start();

    let hello = Frame::read_from(&mut server).unwrap();

    assert_eq!(hello.kind, MessageKind::Hello);

    Frame::new(MessageKind::HelloAck, 999, vec![])
        .unwrap()
        .write_to(&mut server)
        .unwrap();

    drop(server);

    assert!(!child.wait_bounded().unwrap().success());
}

#[test]
fn disconnected_server_is_handled() {
    let (mut child, server) = start();

    drop(server);

    assert!(!child.wait_bounded().unwrap().success());
}

#[test]
fn incorrect_status_response_is_rejected() {
    let (mut child, mut server) = start();

    let hello = Frame::read_from(&mut server).unwrap();

    Frame::new(MessageKind::HelloAck, hello.request_id, vec![])
        .unwrap()
        .write_to(&mut server)
        .unwrap();

    let request = Frame::read_from(&mut server).unwrap();

    assert_eq!(request.kind, MessageKind::Status);
    assert_eq!(request.payload, b"org.repados.system");

    Frame::new(
        MessageKind::Status,
        request.request_id,
        b"InvalidState".to_vec(),
    )
    .unwrap()
    .write_to(&mut server)
    .unwrap();

    drop(server);

    assert!(!child.wait_bounded().unwrap().success());
}
