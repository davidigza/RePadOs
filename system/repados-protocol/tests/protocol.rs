use repados_protocol::*;
use std::io::Cursor;

fn encoded() -> Vec<u8> {
    let frame = Frame::new(MessageKind::Launch, 42, b"org.repados.system".to_vec()).unwrap();

    let mut bytes = Vec::new();
    frame.write_to(&mut bytes).unwrap();
    bytes
}

#[test]
fn frame_roundtrip() {
    let bytes = encoded();

    let frame = Frame::read_from(&mut Cursor::new(bytes)).unwrap();

    assert_eq!(frame.kind, MessageKind::Launch);
    assert_eq!(frame.request_id, 42);
    assert_eq!(frame.payload, b"org.repados.system");
}

#[test]
fn empty_payload() {
    let frame = Frame::new(MessageKind::Ping, 1, vec![]).unwrap();

    let mut bytes = Vec::new();
    frame.write_to(&mut bytes).unwrap();

    assert_eq!(Frame::read_from(&mut Cursor::new(bytes)).unwrap(), frame);
}

#[test]
fn rejects_bad_magic() {
    let mut bytes = encoded();
    bytes[0] = 0;

    assert!(Frame::read_from(&mut Cursor::new(bytes)).is_err());
}

#[test]
fn rejects_bad_version() {
    let mut bytes = encoded();
    bytes[4..6].copy_from_slice(&99u16.to_le_bytes());

    assert!(Frame::read_from(&mut Cursor::new(bytes)).is_err());
}

#[test]
fn rejects_unknown_kind() {
    let mut bytes = encoded();
    bytes[6..8].copy_from_slice(&999u16.to_le_bytes());

    assert!(Frame::read_from(&mut Cursor::new(bytes)).is_err());
}

#[test]
fn rejects_oversized_payload() {
    assert!(Frame::new(MessageKind::Ping, 1, vec![0; MAX_PAYLOAD + 1]).is_err());
}

#[test]
fn rejects_oversized_header() {
    let mut bytes = encoded();

    bytes[12..16].copy_from_slice(&((MAX_PAYLOAD + 1) as u32).to_le_bytes());

    assert!(Frame::read_from(&mut Cursor::new(bytes)).is_err());
}

#[test]
fn rejects_truncated_frames() {
    let bytes = encoded();

    for size in 0..bytes.len() {
        assert!(Frame::read_from(&mut Cursor::new(&bytes[..size])).is_err());
    }
}

#[test]
fn accepts_maximum_payload() {
    let frame = Frame::new(MessageKind::Status, 7, vec![42; MAX_PAYLOAD]).unwrap();

    let mut bytes = Vec::new();
    frame.write_to(&mut bytes).unwrap();

    assert_eq!(Frame::read_from(&mut Cursor::new(bytes)).unwrap(), frame);
}

#[test]
fn accepts_valid_app_ids() {
    for id in [
        "org.repados.system",
        "org.repados.browser",
        "org.repados.media-player",
    ] {
        assert_eq!(AppId::parse(id).unwrap().as_str(), id);
    }
}

#[test]
fn rejects_invalid_app_ids() {
    for id in [
        "",
        "../system",
        "/bin/sh",
        "org..system",
        "org.repados.",
        "Org.RePadOS",
        "org.repados.system;sh",
        "org repados",
        "org.repados.123",
    ] {
        assert!(AppId::parse(id).is_err(), "{id}");
    }

    assert!(AppId::parse(&"a".repeat(65)).is_err());
}

#[test]
fn lifecycle_valid_transitions() {
    use AppState::*;

    for (from, to) in [
        (Registered, Starting),
        (Starting, Running),
        (Running, Background),
        (Background, Running),
        (Running, Stopping),
        (Stopping, Stopped),
        (Stopped, Starting),
        (Starting, Failed),
        (Failed, Starting),
    ] {
        assert!(from.can_transition_to(to));
    }
}

#[test]
fn lifecycle_invalid_transitions() {
    use AppState::*;

    for (from, to) in [
        (Registered, Running),
        (Registered, Background),
        (Stopped, Running),
        (Failed, Running),
        (Stopping, Background),
        (Running, Registered),
    ] {
        assert!(!from.can_transition_to(to));
    }
}

#[test]
fn multiple_frames_in_stream() {
    let mut bytes = encoded();
    bytes.extend(encoded());

    let mut cursor = Cursor::new(bytes);

    let first = Frame::read_from(&mut cursor).unwrap();
    let second = Frame::read_from(&mut cursor).unwrap();

    assert_eq!(first, second);
}

#[test]
fn writer_rechecks_payload_limit() {
    let mut frame = Frame::new(MessageKind::Ping, 1, vec![]).unwrap();

    frame.payload.resize(MAX_PAYLOAD + 1, 0);

    let mut bytes = Vec::new();

    assert!(frame.write_to(&mut bytes).is_err());
    assert!(bytes.is_empty());
}
