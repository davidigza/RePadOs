#![cfg(unix)]

use repados_app_manager::{Manifest, Registry, ipc::serve_session};
use repados_protocol::{Frame, MessageKind};
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

const MANIFEST: &str = include_str!("../../../apps/manifests/org.repados.system.app");

fn registry() -> Registry {
    let mut registry = Registry::new();

    registry
        .register(Manifest::parse(MANIFEST).unwrap())
        .unwrap();

    registry
}

fn frame(kind: MessageKind, id: u32, payload: &[u8]) -> Frame {
    Frame::new(kind, id, payload.to_vec()).unwrap()
}

fn exchange(request: Frame) -> Frame {
    let (mut client, server) = UnixStream::pair().unwrap();

    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();

    client
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();

    let worker = thread::spawn(move || {
        serve_session(&registry(), server).unwrap();
    });

    frame(MessageKind::Hello, 1, b"")
        .write_to(&mut client)
        .unwrap();

    let hello = Frame::read_from(&mut client).unwrap();

    assert_eq!(hello.kind, MessageKind::HelloAck);
    assert_eq!(hello.request_id, 1);

    request.write_to(&mut client).unwrap();

    let reply = Frame::read_from(&mut client).unwrap();

    assert_eq!(reply.request_id, request.request_id);

    worker.join().unwrap();

    reply
}

#[test]
fn ping_pong() {
    let reply = exchange(frame(MessageKind::Ping, 2, b""));

    assert_eq!(reply.kind, MessageKind::Pong);
    assert!(reply.payload.is_empty());
}

#[test]
fn lists_registered_apps() {
    let reply = exchange(frame(MessageKind::ListApps, 2, b""));

    assert_eq!(reply.kind, MessageKind::ListApps);
    assert_eq!(reply.payload, b"org.repados.system");
}

#[test]
fn reports_application_state() {
    let reply = exchange(frame(MessageKind::Status, 2, b"org.repados.system"));

    assert_eq!(reply.kind, MessageKind::Status);
    assert_eq!(reply.payload, b"Registered");
}

#[test]
fn rejects_unknown_application() {
    let reply = exchange(frame(MessageKind::Status, 2, b"org.repados.unknown"));

    assert_eq!(reply.kind, MessageKind::Error);
}

#[test]
fn rejects_invalid_application_id() {
    let reply = exchange(frame(MessageKind::Status, 2, b"../bin/sh"));

    assert_eq!(reply.kind, MessageKind::Error);
}

#[test]
fn rejects_invalid_utf8() {
    let reply = exchange(frame(MessageKind::Status, 2, &[0xff, 0xfe]));

    assert_eq!(reply.kind, MessageKind::Error);
}

#[test]
fn production_operations_are_disabled() {
    for kind in [
        MessageKind::Launch,
        MessageKind::Stop,
        MessageKind::Foreground,
        MessageKind::Background,
        MessageKind::ReturnHome,
    ] {
        let reply = exchange(frame(kind, 2, b"org.repados.system"));

        assert_eq!(reply.kind, MessageKind::Error);
        assert_eq!(reply.payload, b"operation disabled");
    }
}

#[test]
fn rejects_unexpected_payload() {
    let reply = exchange(frame(MessageKind::Ping, 2, b"unexpected"));

    assert_eq!(reply.kind, MessageKind::Error);
}

#[test]
fn rejects_duplicate_request_id() {
    let reply = exchange(frame(MessageKind::Ping, 1, b""));

    assert_eq!(reply.kind, MessageKind::Error);
}

#[test]
fn rejects_zero_request_id() {
    let reply = exchange(frame(MessageKind::Ping, 0, b""));

    assert_eq!(reply.kind, MessageKind::Error);
}

#[test]
fn requires_handshake() {
    let (mut client, server) = UnixStream::pair().unwrap();

    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();

    let worker = thread::spawn(move || {
        serve_session(&registry(), server).unwrap();
    });

    frame(MessageKind::ListApps, 1, b"")
        .write_to(&mut client)
        .unwrap();

    let reply = Frame::read_from(&mut client).unwrap();

    assert_eq!(reply.kind, MessageKind::Error);
    assert_eq!(reply.payload, b"handshake required");

    worker.join().unwrap();
}

#[test]
fn handles_disconnected_client() {
    let (client, server) = UnixStream::pair().unwrap();

    drop(client);

    assert!(serve_session(&registry(), server).is_err());
}
