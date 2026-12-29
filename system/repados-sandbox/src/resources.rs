//! Supervisor-owned kernel limits, independent of graphical reservations.
use std::io;

pub const MIB: u64 = 1 << 20;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    max: u64,
    high: Option<u64>,
    tasks: u32,
}
impl Limits {
    pub fn new(max_mib: u64, high_mib: Option<u64>, tasks: u32) -> io::Result<Self> {
        let bytes = |n: u64| {
            n.checked_mul(MIB)
                .filter(|v| *v != 0)
                .ok_or(io::ErrorKind::InvalidInput)
        };
        let max = bytes(max_mib)?;
        let high = high_mib.map(bytes).transpose()?;
        if tasks == 0 || tasks > 8 || max > 256 * MIB || high.is_some_and(|v| v >= max) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self { max, high, tasks })
    }
    pub const fn graphics() -> Self {
        Self {
            max: 64 * MIB,
            high: None,
            tasks: 8,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Slot {
    System,
    Peer,
    Diagnostic,
}
impl Slot {
    pub const fn name(self) -> &'static str {
        match self {
            Self::System => "repados-system",
            Self::Peer => "repados-peer",
            Self::Diagnostic => "repados-diagnostic",
        }
    }
}

#[cfg(any(test, target_os = "linux"))]
fn counter(text: &str, key: &str) -> io::Result<u64> {
    let mut found = None;
    for line in text.lines() {
        let mut fields = line.split_ascii_whitespace();
        if fields.next() != Some(key) {
            continue;
        }
        let value = fields
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or(io::ErrorKind::InvalidData)?;
        if fields.next().is_some() || found.replace(value).is_some() {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    found.ok_or(io::ErrorKind::InvalidData.into())
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{Group, Usage};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries() {
        for n in [0, 257, u64::MAX] {
            assert!(Limits::new(n, None, 1).is_err());
        }
        for n in [0, 64, 65, u64::MAX] {
            assert!(Limits::new(64, Some(n), 1).is_err());
        }
        for n in [0, 9, u32::MAX] {
            assert!(Limits::new(64, None, n).is_err());
        }
        assert_eq!(Limits::new(64, None, 8).unwrap(), Limits::graphics());
        assert_eq!(Limits::new(64, Some(48), 8).unwrap().high, Some(48 * MIB));
    }
    #[test]
    fn exact_counters() {
        assert_eq!(counter("oom 1\noom_kill 2\n", "oom_kill").unwrap(), 2);
        for bad in [
            "",
            "oom_kill 1",
            "oom 1 2",
            "oom -1",
            "oom 1\noom 2",
            "oom 18446744073709551616",
        ] {
            assert!(counter(bad, "oom").is_err());
        }
    }
    #[test]
    fn distinct_slots() {
        let mut names = std::collections::BTreeSet::new();
        for slot in [Slot::System, Slot::Peer, Slot::Diagnostic] {
            assert!(names.insert(slot.name()) && !slot.name().contains('/'));
        }
    }
}
