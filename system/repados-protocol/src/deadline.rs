use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

/// Recompute the remaining budget even on partial reads and writes.
pub struct Deadline(UnixStream, Instant);
impl Deadline {
    pub fn new(socket: UnixStream, budget: Duration) -> io::Result<Self> {
        let end = Instant::now()
            .checked_add(budget)
            .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(Self(socket, end))
    }
    fn remaining(&self) -> io::Result<Duration> {
        self.1
            .checked_duration_since(Instant::now())
            .filter(|t| !t.is_zero())
            .ok_or(io::ErrorKind::TimedOut.into())
    }
}
impl Read for Deadline {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.0.set_read_timeout(Some(self.remaining()?))?;
        self.0.read(b)
    }
}
impl Write for Deadline {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.set_write_timeout(Some(self.remaining()?))?;
        self.0.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
#[test]
fn partial_header_expires() {
    let (a, mut b) = UnixStream::pair().unwrap();
    let mut stream = Deadline::new(a, Duration::from_millis(50)).unwrap();
    b.write_all(b"RP").unwrap();
    assert!(crate::Frame::read_from(&mut stream).is_err());
    b.write_all(b"AD").unwrap();
    assert_eq!(
        stream.read(&mut [0]).unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
}
