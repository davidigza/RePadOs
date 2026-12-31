#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};

pub const MIB: u64 = 1024 * 1024;

pub const DEFAULT_GLOBAL_BYTES: u64 = 96 * MIB;
pub const DEFAULT_APP_BYTES: u64 = 24 * MIB;
pub const MAX_RESERVATION_BYTES: u64 = 12 * MIB;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetSnapshot {
    pub capacity: u64,
    pub used: u64,
    pub peak: u64,
    pub reservations: u64,
    pub applications: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppSnapshot {
    pub capacity: u64,
    pub used: u64,
    pub reservations: u64,
}

#[derive(Debug, Default)]
struct AppUsage {
    used: u64,
    reservations: u64,
}

#[derive(Debug, Default)]
struct State {
    used: u64,
    peak: u64,
    reservations: u64,
    apps: BTreeMap<String, AppUsage>,
}

#[derive(Debug)]
struct Inner {
    global_limit: u64,
    app_limit: u64,
    state: Mutex<State>,
}

#[derive(Debug, Clone)]
pub struct MemoryBudget {
    inner: Arc<Inner>,
}

#[derive(Debug)]
#[must_use = "Dropping the reservation releases its budget"]
pub struct Reservation {
    inner: Arc<Inner>,
    app_id: String,
    bytes: u64,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn exhausted(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::OutOfMemory, message)
}

fn valid_app_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.split('.').all(|segment| {
            !segment.is_empty()
                && segment.as_bytes()[0].is_ascii_lowercase()
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

impl Inner {
    fn lock(&self) -> io::Result<MutexGuard<'_, State>> {
        self.state
            .lock()
            .map_err(|_| io::Error::other("Memory budget state poisoned"))
    }
}

impl MemoryBudget {
    pub fn new(global_limit: u64, app_limit: u64) -> io::Result<Self> {
        if global_limit == 0
            || app_limit == 0
            || app_limit > global_limit
            || global_limit > 512 * MIB
            || !global_limit.is_multiple_of(4)
            || !app_limit.is_multiple_of(4)
        {
            return Err(invalid("Invalid memory budget limits"));
        }

        Ok(Self {
            inner: Arc::new(Inner {
                global_limit,
                app_limit,
                state: Mutex::new(State::default()),
            }),
        })
    }

    pub fn graphics_default() -> Self {
        Self::new(DEFAULT_GLOBAL_BYTES, DEFAULT_APP_BYTES).expect("Valid default graphics budget")
    }

    pub fn reserve(&self, app_id: &str, bytes: u64) -> io::Result<Reservation> {
        if !valid_app_id(app_id) {
            return Err(invalid("Invalid application identifier"));
        }

        if bytes == 0 || bytes > MAX_RESERVATION_BYTES || !bytes.is_multiple_of(4) {
            return Err(invalid("Invalid reservation size"));
        }

        let mut state = self.inner.lock()?;

        let global_next = state
            .used
            .checked_add(bytes)
            .ok_or_else(|| exhausted("Global budget overflow"))?;

        if global_next > self.inner.global_limit {
            return Err(exhausted("Global graphics budget exhausted"));
        }

        let app_used = state.apps.get(app_id).map_or(0, |usage| usage.used);

        let app_next = app_used
            .checked_add(bytes)
            .ok_or_else(|| exhausted("Application budget overflow"))?;

        if app_next > self.inner.app_limit {
            return Err(exhausted("Application graphics budget exhausted"));
        }

        let id = app_id.to_owned();

        let usage = state.apps.entry(id.clone()).or_default();

        usage.used = app_next;
        usage.reservations += 1;

        state.used = global_next;
        state.reservations += 1;
        state.peak = state.peak.max(global_next);

        Ok(Reservation {
            inner: Arc::clone(&self.inner),
            app_id: id,
            bytes,
        })
    }

    pub fn snapshot(&self) -> io::Result<BudgetSnapshot> {
        let state = self.inner.lock()?;

        Ok(BudgetSnapshot {
            capacity: self.inner.global_limit,
            used: state.used,
            peak: state.peak,
            reservations: state.reservations,
            applications: state.apps.len(),
        })
    }

    pub fn app_snapshot(&self, app_id: &str) -> io::Result<AppSnapshot> {
        if !valid_app_id(app_id) {
            return Err(invalid("Invalid application identifier"));
        }

        let state = self.inner.lock()?;

        let (used, reservations) = state
            .apps
            .get(app_id)
            .map_or((0, 0), |usage| (usage.used, usage.reservations));

        Ok(AppSnapshot {
            capacity: self.inner.app_limit,
            used,
            reservations,
        })
    }
}

impl Reservation {
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    /// Atomically moves this reservation to another accounting owner.
    ///
    /// Global usage, reservation count and peak usage remain unchanged.
    /// On a recoverable error the original reservation remains intact.
    pub fn transfer_to(&mut self, destination: &str) -> io::Result<()> {
        if !valid_app_id(destination) {
            return Err(invalid("Invalid destination identifier"));
        }

        let mut state = self.inner.lock()?;

        if self.app_id == destination {
            return Ok(());
        }

        let destination_used = state.apps.get(destination).map_or(0, |usage| usage.used);

        let destination_next = destination_used
            .checked_add(self.bytes)
            .ok_or_else(|| exhausted("Destination budget overflow"))?;

        if destination_next > self.inner.app_limit {
            return Err(exhausted("Destination budget exhausted"));
        }

        let destination_id = destination.to_owned();

        let destination_usage = state.apps.entry(destination_id.clone()).or_default();

        destination_usage.used = destination_next;
        destination_usage.reservations += 1;

        let remove_source = {
            let source = state
                .apps
                .get_mut(&self.app_id)
                .expect("Reservation accounting invariant");

            source.used -= self.bytes;
            source.reservations -= 1;

            source.reservations == 0
        };

        if remove_source {
            state.apps.remove(&self.app_id);
        }

        self.app_id = destination_id;

        Ok(())
    }

    pub fn release(self) {
        drop(self);
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let Ok(mut state) = self.inner.state.lock() else {
            // Poisoned accounting remains fail-closed.
            return;
        };

        let remove = {
            let usage = state
                .apps
                .get_mut(&self.app_id)
                .expect("Reservation accounting invariant");

            usage.used -= self.bytes;
            usage.reservations -= 1;

            usage.reservations == 0
        };

        if remove {
            state.apps.remove(&self.app_id);
        }

        state.used -= self.bytes;
        state.reservations -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "org.repados.system";
    const FRAME: u64 = 12 * MIB;

    #[test]
    fn default_budget() {
        let budget = MemoryBudget::graphics_default();
        let state = budget.snapshot().unwrap();

        assert_eq!(state.capacity, 96 * MIB);
        assert_eq!(state.used, 0);
        assert_eq!(state.peak, 0);
        assert_eq!(state.reservations, 0);
        assert_eq!(state.applications, 0);
    }

    #[test]
    fn invalid_configuration() {
        for (global, app) in [
            (0, 0),
            (MIB, 0),
            (MIB, 2 * MIB),
            (513 * MIB, MIB),
            (MIB + 1, MIB),
            (MIB, 3),
        ] {
            assert!(MemoryBudget::new(global, app).is_err());
        }
    }

    #[test]
    fn full_retina_reservation() {
        let budget = MemoryBudget::graphics_default();
        let reservation = budget.reserve(APP, FRAME).unwrap();

        assert_eq!(reservation.bytes(), 12_582_912);
        assert_eq!(reservation.app_id(), APP);
        assert_eq!(budget.snapshot().unwrap().used, FRAME);
    }

    #[test]
    fn double_buffer_allowed() {
        let budget = MemoryBudget::graphics_default();

        let _first = budget.reserve(APP, FRAME).unwrap();
        let _second = budget.reserve(APP, FRAME).unwrap();

        let state = budget.app_snapshot(APP).unwrap();

        assert_eq!(state.used, 24 * MIB);
        assert_eq!(state.reservations, 2);
    }

    #[test]
    fn third_buffer_denied() {
        let budget = MemoryBudget::graphics_default();

        let _first = budget.reserve(APP, FRAME).unwrap();
        let _second = budget.reserve(APP, FRAME).unwrap();

        let before = budget.snapshot().unwrap();

        let error = budget.reserve(APP, FRAME).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);

        assert_eq!(budget.snapshot().unwrap(), before);
    }

    #[test]
    fn global_budget_enforced() {
        let budget = MemoryBudget::graphics_default();
        let mut reservations = Vec::new();

        for i in 0..8 {
            let id = format!("org.repados.app{i}");

            reservations.push(budget.reserve(&id, FRAME).unwrap());
        }

        let before = budget.snapshot().unwrap();

        assert_eq!(before.used, 96 * MIB);
        assert_eq!(before.reservations, 8);

        assert!(budget.reserve("org.repados.extra", FRAME).is_err());

        assert_eq!(budget.snapshot().unwrap(), before);
    }

    #[test]
    fn automatic_release() {
        let budget = MemoryBudget::graphics_default();

        {
            let _reservation = budget.reserve(APP, FRAME).unwrap();

            assert_eq!(budget.snapshot().unwrap().used, FRAME);
        }

        let state = budget.snapshot().unwrap();

        assert_eq!(state.used, 0);
        assert_eq!(state.reservations, 0);
        assert_eq!(state.applications, 0);
        assert_eq!(state.peak, FRAME);
    }

    #[test]
    fn explicit_release() {
        let budget = MemoryBudget::graphics_default();

        budget.reserve(APP, FRAME).unwrap().release();

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn released_capacity_reusable() {
        let budget = MemoryBudget::graphics_default();

        for _ in 0..1000 {
            let reservation = budget.reserve(APP, FRAME).unwrap();

            drop(reservation);
        }

        let state = budget.snapshot().unwrap();

        assert_eq!(state.used, 0);
        assert_eq!(state.peak, FRAME);
        assert_eq!(state.reservations, 0);
        assert_eq!(state.applications, 0);
    }

    #[test]
    fn invalid_sizes_denied() {
        let budget = MemoryBudget::graphics_default();

        for size in [0, 1, 3, FRAME + 4, u64::MAX] {
            assert!(budget.reserve(APP, size).is_err());
        }

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn invalid_identifiers_denied() {
        let budget = MemoryBudget::graphics_default();

        for id in [
            "",
            ".org",
            "org.",
            "org..repados",
            "../system",
            "org/repados",
            "ORG.REPADOS",
            "org.123",
        ] {
            assert!(budget.reserve(id, FRAME).is_err());
        }

        assert_eq!(budget.snapshot().unwrap().applications, 0);
    }

    #[test]
    fn unknown_application_has_no_usage() {
        let budget = MemoryBudget::graphics_default();

        let state = budget.app_snapshot(APP).unwrap();

        assert_eq!(state.used, 0);
        assert_eq!(state.reservations, 0);

        assert_eq!(budget.snapshot().unwrap().applications, 0);
    }

    #[test]
    fn cloned_handles_share_budget() {
        let budget = MemoryBudget::graphics_default();
        let other = budget.clone();

        let reservation = other.reserve(APP, FRAME).unwrap();

        assert_eq!(budget.snapshot().unwrap().used, FRAME);

        drop(reservation);

        assert_eq!(other.snapshot().unwrap().used, 0);
    }

    #[test]
    fn reservation_survives_budget_handle() {
        let budget = MemoryBudget::graphics_default();
        let observer = budget.clone();

        let reservation = budget.reserve(APP, FRAME).unwrap();

        drop(budget);

        assert_eq!(observer.snapshot().unwrap().used, FRAME);

        drop(reservation);

        assert_eq!(observer.snapshot().unwrap().used, 0);
    }

    #[test]
    fn error_unwinding_releases_reservation() {
        let budget = MemoryBudget::graphics_default();

        let result = (|| -> io::Result<()> {
            let _reservation = budget.reserve(APP, FRAME)?;

            Err(io::Error::other("Simulated failure"))
        })();

        assert!(result.is_err());

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn panic_unwinding_releases_reservation() {
        let budget = MemoryBudget::graphics_default();

        let result = std::panic::catch_unwind(|| {
            let _reservation = budget.reserve(APP, FRAME).unwrap();

            panic!("Intentional diagnostic panic");
        });

        assert!(result.is_err());

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn concurrent_global_budget() {
        use std::sync::Barrier;

        let budget = MemoryBudget::graphics_default();

        let start = Arc::new(Barrier::new(17));
        let reserved = Arc::new(Barrier::new(17));
        let release = Arc::new(Barrier::new(17));

        let mut workers = Vec::new();

        for i in 0..16 {
            let budget = budget.clone();
            let start = Arc::clone(&start);
            let reserved = Arc::clone(&reserved);
            let release = Arc::clone(&release);

            workers.push(std::thread::spawn(move || {
                let id = format!("org.repados.app{i}");

                start.wait();

                let reservation = budget.reserve(&id, FRAME);

                reserved.wait();
                release.wait();

                reservation.is_ok()
            }));
        }

        start.wait();
        reserved.wait();

        let state = budget.snapshot().unwrap();

        release.wait();

        let successes = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .filter(|success| *success)
            .count();

        assert_eq!(successes, 8);
        assert_eq!(state.used, 96 * MIB);
        assert_eq!(state.reservations, 8);

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn concurrent_application_budget() {
        use std::sync::Barrier;

        let budget = MemoryBudget::graphics_default();

        let reserved = Arc::new(Barrier::new(9));
        let release = Arc::new(Barrier::new(9));

        let mut workers = Vec::new();

        for _ in 0..8 {
            let budget = budget.clone();
            let reserved = Arc::clone(&reserved);
            let release = Arc::clone(&release);

            workers.push(std::thread::spawn(move || {
                let reservation = budget.reserve(APP, FRAME);

                reserved.wait();
                release.wait();

                reservation.is_ok()
            }));
        }

        reserved.wait();

        let state = budget.app_snapshot(APP).unwrap();

        release.wait();

        let successes = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .filter(|success| *success)
            .count();

        assert_eq!(successes, 2);
        assert_eq!(state.used, 24 * MIB);

        assert_eq!(budget.snapshot().unwrap().used, 0);
    }

    #[test]
    fn partial_release_preserves_other_reservations() {
        let budget = MemoryBudget::graphics_default();

        let first = budget.reserve(APP, FRAME).unwrap();
        let second = budget.reserve(APP, FRAME).unwrap();

        drop(first);

        let state = budget.app_snapshot(APP).unwrap();

        assert_eq!(state.used, FRAME);
        assert_eq!(state.reservations, 1);

        drop(second);

        assert_eq!(budget.snapshot().unwrap().applications, 0);
    }

    #[test]
    fn peak_usage_preserved() {
        let budget = MemoryBudget::graphics_default();

        let first = budget.reserve(APP, FRAME).unwrap();
        let second = budget.reserve(APP, FRAME).unwrap();

        drop(first);
        drop(second);

        let state = budget.snapshot().unwrap();

        assert_eq!(state.used, 0);
        assert_eq!(state.peak, 24 * MIB);
    }
}

#[cfg(test)]
mod transfer_tests {
    use super::*;

    const APP: &str = "org.repados.system";
    const COMPOSITOR: &str = "org.repados.compositor";
    const FRAME: u64 = 12 * MIB;

    #[test]
    fn transfer_preserves_global_accounting() {
        let budget = MemoryBudget::graphics_default();

        let _surface = budget.reserve(APP, FRAME).unwrap();
        let mut buffer = budget.reserve(APP, FRAME).unwrap();

        let before = budget.snapshot().unwrap();

        buffer.transfer_to(COMPOSITOR).unwrap();

        let after = budget.snapshot().unwrap();

        assert_eq!(before.used, after.used);
        assert_eq!(before.peak, after.peak);
        assert_eq!(before.reservations, after.reservations);

        assert_eq!(buffer.app_id(), COMPOSITOR);
        assert_eq!(buffer.bytes(), FRAME);

        assert_eq!(budget.app_snapshot(APP).unwrap().used, FRAME);
        assert_eq!(budget.app_snapshot(COMPOSITOR).unwrap().used, FRAME);
    }

    #[test]
    fn transfer_releases_original_owner() {
        let budget = MemoryBudget::graphics_default();

        let mut reservation = budget.reserve(APP, FRAME).unwrap();

        reservation.transfer_to(COMPOSITOR).unwrap();

        assert_eq!(budget.app_snapshot(APP).unwrap().used, 0);
        assert_eq!(budget.snapshot().unwrap().applications, 1);

        drop(reservation);

        let final_state = budget.snapshot().unwrap();

        assert_eq!(final_state.used, 0);
        assert_eq!(final_state.reservations, 0);
        assert_eq!(final_state.applications, 0);
        assert_eq!(final_state.peak, FRAME);
    }

    #[test]
    fn transfer_rejects_exhausted_destination() {
        let budget = MemoryBudget::graphics_default();

        let _first = budget.reserve(COMPOSITOR, FRAME).unwrap();
        let _second = budget.reserve(COMPOSITOR, FRAME).unwrap();

        let mut reservation = budget.reserve(APP, FRAME).unwrap();

        let before = budget.snapshot().unwrap();
        let source_before = budget.app_snapshot(APP).unwrap();
        let destination_before = budget.app_snapshot(COMPOSITOR).unwrap();

        let error = reservation.transfer_to(COMPOSITOR).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);
        assert_eq!(reservation.app_id(), APP);

        assert_eq!(budget.snapshot().unwrap(), before);
        assert_eq!(budget.app_snapshot(APP).unwrap(), source_before);
        assert_eq!(budget.app_snapshot(COMPOSITOR).unwrap(), destination_before);
    }

    #[test]
    fn transfer_rejects_invalid_destination() {
        let budget = MemoryBudget::graphics_default();

        let mut reservation = budget.reserve(APP, FRAME).unwrap();
        let before = budget.snapshot().unwrap();

        for destination in ["", "../compositor", "INVALID"] {
            let error = reservation.transfer_to(destination).unwrap_err();

            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
            assert_eq!(reservation.app_id(), APP);
            assert_eq!(budget.snapshot().unwrap(), before);
        }
    }

    #[test]
    fn transfer_same_owner_is_noop() {
        let budget = MemoryBudget::graphics_default();

        let mut reservation = budget.reserve(APP, FRAME).unwrap();
        let before = budget.snapshot().unwrap();

        reservation.transfer_to(APP).unwrap();

        assert_eq!(reservation.app_id(), APP);
        assert_eq!(budget.snapshot().unwrap(), before);
    }

    #[test]
    fn transfer_repeated_roundtrip() {
        let budget = MemoryBudget::graphics_default();

        let mut reservation = budget.reserve(APP, FRAME).unwrap();
        let before = budget.snapshot().unwrap();

        for _ in 0..1000 {
            reservation.transfer_to(COMPOSITOR).unwrap();
            reservation.transfer_to(APP).unwrap();

            assert_eq!(budget.snapshot().unwrap(), before);
            assert_eq!(budget.app_snapshot(COMPOSITOR).unwrap().used, 0);
        }

        drop(reservation);

        assert_eq!(budget.snapshot().unwrap().used, 0);
        assert_eq!(budget.snapshot().unwrap().applications, 0);
    }

    #[test]
    fn transfer_concurrent_destination_limit() {
        use std::sync::Barrier;

        let budget = MemoryBudget::graphics_default();
        let barrier = Arc::new(Barrier::new(8));

        let mut workers = Vec::new();

        for i in 0..8 {
            let id = format!("org.repados.app{i}");

            let mut reservation = budget.reserve(&id, FRAME).unwrap();

            let barrier = Arc::clone(&barrier);

            workers.push(std::thread::spawn(move || {
                barrier.wait();

                let result = reservation.transfer_to(COMPOSITOR);

                match result {
                    Ok(()) => (true, reservation),
                    Err(error) => {
                        assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);
                        assert_eq!(reservation.app_id(), id);
                        (false, reservation)
                    }
                }
            }));
        }

        let results: Vec<_> = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect();

        let successes = results.iter().filter(|(success, _)| *success).count();

        assert_eq!(successes, 2);
        assert_eq!(budget.app_snapshot(COMPOSITOR).unwrap().used, 24 * MIB);

        let state = budget.snapshot().unwrap();

        assert_eq!(state.used, 96 * MIB);
        assert_eq!(state.peak, 96 * MIB);
        assert_eq!(state.reservations, 8);

        drop(results);

        let final_state = budget.snapshot().unwrap();

        assert_eq!(final_state.used, 0);
        assert_eq!(final_state.reservations, 0);
        assert_eq!(final_state.applications, 0);
    }
}
