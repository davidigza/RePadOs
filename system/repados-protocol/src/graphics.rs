//! Private RPAD graphics v1. One outstanding request. No public socket.
use crate::{Frame, MessageKind as Kind};
use std::io::{self, Read, Write};

pub const SYSTEM: &[u8] = b"org.repados.system/graphics/1";
pub const READY: &[u8] = b"ready";
pub const SNAPSHOT: &[u8] = b"RGBA8888/1536x2048";
pub const MAX_REQUEST: u32 = 64;

pub fn expect(input: &mut impl Read, kind: Kind, id: u32, payload: &[u8]) -> io::Result<()> {
    let f = Frame::read_from(input)?;
    if (f.kind, f.request_id, f.payload.as_slice()) != (kind, id, payload) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}
pub fn send(out: &mut impl Write, kind: Kind, id: u32, data: &[u8]) -> io::Result<()> {
    Frame::new(kind, id, data.to_vec())?.write_to(out)?;
    out.flush()
}
#[derive(Debug, PartialEq)]
pub enum Request {
    Draw,
    Tap(u32, u32),
    Close,
}
impl Request {
    pub fn write(&self, out: &mut impl Write, id: u32) -> io::Result<()> {
        match *self {
            Self::Draw => send(out, Kind::Foreground, id, &[]),
            Self::Tap(x, y) => send(
                out,
                Kind::Foreground,
                id,
                &[x.to_le_bytes(), y.to_le_bytes()].concat(),
            ),
            Self::Close => send(out, Kind::Stop, id, &[]),
        }
    }
    pub fn read(input: &mut impl Read, id: u32) -> io::Result<Self> {
        let f = Frame::read_from(input)?;
        if f.request_id != id || !(2..=MAX_REQUEST).contains(&id) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        match (f.kind, f.payload.as_slice()) {
            (Kind::Foreground, []) if id == 2 => Ok(Self::Draw),
            (Kind::Foreground, b) if id > 2 && b.len() == 8 => {
                let x = u32::from_le_bytes(b[..4].try_into().unwrap());
                let y = u32::from_le_bytes(b[4..].try_into().unwrap());
                if x >= 1536 || y >= 2048 {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                Ok(Self::Tap(x, y))
            }
            (Kind::Stop, []) => Ok(Self::Close),
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }
}
#[test]
fn hostile_requests() {
    for (r, id) in [
        (Request::Draw, 3),
        (Request::Tap(1536, 0), 3),
        (Request::Tap(0, 2048), 3),
        (Request::Close, 65),
    ] {
        let mut bytes = Vec::new();
        r.write(&mut bytes, id).unwrap();
        for n in 0..=bytes.len() {
            assert!(Request::read(&mut &bytes[..n], id).is_err());
        }
    }
}

/// Archived fixture observations only. Never interpreted as live authorization.
#[derive(Debug, PartialEq)]
pub struct Fixture {
    pub percent: u8,
    pub decic: i32,
    pub ua: i32,
    pub configured: bool,
    pub limit_ua: u32,
}
impl Fixture {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = vec![self.percent, u8::from(self.configured)];
        b.extend(self.decic.to_le_bytes());
        b.extend(self.ua.to_le_bytes());
        b.extend(self.limit_ua.to_le_bytes());
        b
    }
    pub fn decode(b: &[u8]) -> io::Result<Option<Self>> {
        if b.is_empty() {
            return Ok(None);
        }
        if b.len() != 14 || b[0] > 100 || b[1] > 1 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let v = Self {
            percent: b[0],
            configured: b[1] == 1,
            decic: i32::from_le_bytes(b[2..6].try_into().unwrap()),
            ua: i32::from_le_bytes(b[6..10].try_into().unwrap()),
            limit_ua: u32::from_le_bytes(b[10..].try_into().unwrap()),
        };
        if !(-500..=1200).contains(&v.decic)
            || v.ua.unsigned_abs() > 10_000_000
            || v.limit_ua > 10_000_000
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Some(v))
    }
}
#[test]
fn fixture_bounds() {
    assert_eq!(Fixture::decode(&[]).unwrap(), None);
    for n in 1..=256 {
        assert!(Fixture::decode(&vec![255; n]).is_err());
    }
}
