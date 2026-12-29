#![forbid(unsafe_code)]

use std::io::{self, Read, Write};

#[cfg(unix)]
pub mod deadline;
pub const MAGIC: [u8; 4] = *b"RPAD";
pub const VERSION: u16 = 1;
pub const HEADER_SIZE: usize = 16;
pub const MAX_PAYLOAD: usize = 65_536;
pub const MAX_APP_ID: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum MessageKind {
    Hello = 1,
    HelloAck = 2,
    ListApps = 3,
    Launch = 4,
    Stop = 5,
    Status = 6,
    Foreground = 7,
    Background = 8,
    ReturnHome = 9,
    Ping = 10,
    Pong = 11,
    Error = 255,
}

impl TryFrom<u16> for MessageKind {
    type Error = io::Error;

    fn try_from(value: u16) -> io::Result<Self> {
        match value {
            1 => Ok(Self::Hello),
            2 => Ok(Self::HelloAck),
            3 => Ok(Self::ListApps),
            4 => Ok(Self::Launch),
            5 => Ok(Self::Stop),
            6 => Ok(Self::Status),
            7 => Ok(Self::Foreground),
            8 => Ok(Self::Background),
            9 => Ok(Self::ReturnHome),
            10 => Ok(Self::Ping),
            11 => Ok(Self::Pong),
            255 => Ok(Self::Error),
            _ => Err(invalid("unknown message kind")),
        }
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub kind: MessageKind,
    pub request_id: u32,
    pub payload: Vec<u8>,
}

impl Frame {
    pub fn new(kind: MessageKind, request_id: u32, payload: Vec<u8>) -> io::Result<Self> {
        if payload.len() > MAX_PAYLOAD {
            return Err(invalid("payload too large"));
        }

        Ok(Self {
            kind,
            request_id,
            payload,
        })
    }

    pub fn write_to<W: Write>(&self, writer: &mut W) -> io::Result<()> {
        if self.payload.len() > MAX_PAYLOAD {
            return Err(invalid("payload too large"));
        }

        let mut header = [0u8; HEADER_SIZE];

        header[0..4].copy_from_slice(&MAGIC);
        header[4..6].copy_from_slice(&VERSION.to_le_bytes());
        header[6..8].copy_from_slice(&(self.kind as u16).to_le_bytes());
        header[8..12].copy_from_slice(&self.request_id.to_le_bytes());
        header[12..16].copy_from_slice(&(self.payload.len() as u32).to_le_bytes());

        writer.write_all(&header)?;
        writer.write_all(&self.payload)?;

        Ok(())
    }

    pub fn read_from<R: Read>(reader: &mut R) -> io::Result<Self> {
        let mut header = [0u8; HEADER_SIZE];

        reader.read_exact(&mut header)?;

        if header[0..4] != MAGIC {
            return Err(invalid("invalid protocol magic"));
        }

        let version = u16::from_le_bytes(header[4..6].try_into().unwrap());

        if version != VERSION {
            return Err(invalid("unsupported protocol version"));
        }

        let kind = MessageKind::try_from(u16::from_le_bytes(header[6..8].try_into().unwrap()))?;

        let request_id = u32::from_le_bytes(header[8..12].try_into().unwrap());

        let length = u32::from_le_bytes(header[12..16].try_into().unwrap()) as usize;

        if length > MAX_PAYLOAD {
            return Err(invalid("payload too large"));
        }

        let mut payload = vec![0u8; length];

        reader.read_exact(&mut payload)?;

        Ok(Self {
            kind,
            request_id,
            payload,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AppId(String);

impl AppId {
    pub fn parse(value: &str) -> io::Result<Self> {
        if value.is_empty() || value.len() > MAX_APP_ID {
            return Err(invalid("invalid application id length"));
        }

        if !value.split('.').all(|segment| {
            !segment.is_empty()
                && segment.as_bytes()[0].is_ascii_lowercase()
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        }) {
            return Err(invalid("invalid application id"));
        }

        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppState {
    Registered,
    Starting,
    Running,
    Background,
    Stopping,
    Stopped,
    Failed,
}

impl AppState {
    pub fn can_transition_to(self, next: Self) -> bool {
        use AppState::*;

        matches!(
            (self, next),
            (Registered, Starting)
                | (Starting, Running)
                | (Starting, Failed)
                | (Starting, Stopping)
                | (Running, Background)
                | (Running, Stopping)
                | (Running, Stopped)
                | (Running, Failed)
                | (Background, Running)
                | (Background, Stopping)
                | (Background, Stopped)
                | (Background, Failed)
                | (Stopping, Stopped)
                | (Stopping, Failed)
                | (Stopped, Starting)
                | (Failed, Starting)
        )
    }
}

pub mod graphics;
