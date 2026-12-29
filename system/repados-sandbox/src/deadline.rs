//! Shared monotonic deadline for supervised operations.

use std::io;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct Deadline {
    end: Instant,
}

impl Deadline {
    /// Create a deadline using a monotonic clock.
    pub fn new(budget: Duration) -> io::Result<Self> {
        Self::from_start(Instant::now(), budget)
    }

    /// Create a deadline from an existing start time.
    pub fn from_start(start: Instant, budget: Duration) -> io::Result<Self> {
        let end = start
            .checked_add(budget)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Deadline overflow"))?;

        Ok(Self { end })
    }

    pub fn remaining(&self) -> io::Result<Duration> {
        self.remaining_at(Instant::now())
    }

    fn remaining_at(&self, now: Instant) -> io::Result<Duration> {
        match self.end.checked_duration_since(now) {
            Some(duration) if !duration.is_zero() => Ok(duration),
            _ => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Session deadline exceeded",
            )),
        }
    }

    pub fn check(&self) -> io::Result<()> {
        self.remaining().map(|_| ())
    }

    /// Return a positive, rounded-up poll timeout.
    /// Never return a negative or infinite timeout.
    pub fn poll_timeout_ms(&self) -> io::Result<i32> {
        Ok(Self::duration_to_poll_ms(self.remaining()?))
    }

    fn duration_to_poll_ms(duration: Duration) -> i32 {
        let milliseconds = duration.as_nanos().div_ceil(1_000_000);

        milliseconds.min(i32::MAX as u128) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_budget_expires_immediately() {
        let deadline = Deadline::new(Duration::ZERO).unwrap();

        assert_eq!(
            deadline.check().unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
    }

    #[test]
    fn positive_budget_is_available() {
        let start = Instant::now();

        let deadline = Deadline::from_start(start, Duration::from_secs(5)).unwrap();

        assert_eq!(
            deadline.remaining_at(start).unwrap(),
            Duration::from_secs(5)
        );
    }

    #[test]
    fn exact_boundary_is_expired() {
        let start = Instant::now();

        let deadline = Deadline::from_start(start, Duration::from_secs(1)).unwrap();

        assert_eq!(
            deadline
                .remaining_at(start + Duration::from_secs(1))
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
    }

    #[test]
    fn expired_budget_cannot_be_reused() {
        let start = Instant::now();

        let deadline = Deadline::from_start(start, Duration::from_secs(1)).unwrap();

        assert_eq!(
            deadline
                .remaining_at(start + Duration::from_secs(2))
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
    }

    #[test]
    fn operations_share_one_budget() {
        let start = Instant::now();

        let deadline = Deadline::from_start(start, Duration::from_millis(1000)).unwrap();

        for elapsed in [100, 400, 900] {
            assert_eq!(
                deadline
                    .remaining_at(start + Duration::from_millis(elapsed))
                    .unwrap(),
                Duration::from_millis(1000 - elapsed)
            );
        }
    }

    #[test]
    fn copied_deadline_does_not_reset_budget() {
        let start = Instant::now();

        let deadline = Deadline::from_start(start, Duration::from_secs(2)).unwrap();

        let copy = deadline;
        let now = start + Duration::from_secs(1);

        assert_eq!(
            deadline.remaining_at(now).unwrap(),
            copy.remaining_at(now).unwrap()
        );
    }

    #[test]
    fn submillisecond_timeout_rounds_up() {
        assert_eq!(Deadline::duration_to_poll_ms(Duration::from_nanos(1)), 1);
    }

    #[test]
    fn fractional_millisecond_rounds_up() {
        assert_eq!(
            Deadline::duration_to_poll_ms(Duration::from_micros(1500)),
            2
        );
    }

    #[test]
    fn large_poll_timeout_is_clamped() {
        assert_eq!(Deadline::duration_to_poll_ms(Duration::MAX), i32::MAX);
    }

    #[test]
    fn expired_poll_returns_timeout() {
        let deadline = Deadline::new(Duration::ZERO).unwrap();

        assert_eq!(
            deadline.poll_timeout_ms().unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
    }

    #[test]
    fn deadline_overflow_is_rejected() {
        assert_eq!(
            Deadline::new(Duration::MAX).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }
}
