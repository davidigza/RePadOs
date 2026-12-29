use repados_power::*;
use std::path::Path;
fn sample(t: u64) -> Sample {
    Sample::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/phase33")
            .as_path(),
        t,
    )
}
fn simulated(t: u64) -> Sample {
    let mut s = sample(t);
    s.source = Source::Simulated {
        ua: 500000,
        epoch: 1,
    };
    s
}
fn step(m: &mut Monitor, s: Sample) -> State {
    m.update(s, s.at_ms)
}

#[test]
fn phase33() {
    let mut m = Monitor::default();
    let s = sample(1);
    assert_eq!(s.battery.unwrap().ua, -576000);
    assert_eq!(s.charger.unwrap().limit_ua, 100000);
    assert_eq!(step(&mut m, s), State::Revalidating);
    assert_eq!(step(&mut m, sample(2001)), State::Observing);
    assert!(record(s, m.state).contains("\"authorized_ua\":null"));
}
#[test]
fn repeated_initialization_and_crash() {
    for _ in 0..3 {
        let mut m = Monitor::default();
        assert_eq!(m.state, State::Starting);
        assert_eq!(step(&mut m, simulated(0)), State::Revalidating);
        assert_eq!(step(&mut m, simulated(2000)), State::SimulatedOnly);
        drop(Box::new(m));
    }
}
#[test]
fn malformed_sysfs_and_missing_components() {
    let root = std::env::temp_dir().join(format!("repados-power-test-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let b = root.join("power_supply/battery");
    std::fs::create_dir_all(&b).unwrap();
    let read = || Sample::read(&root, 0);
    assert_eq!(read().battery, Err(Fault::MissingBattery));
    assert_eq!(read().charger, Err(Fault::MissingCharger));
    let good = include_str!("../../../tests/fixtures/phase33/power_supply/battery/uevent");
    for text in [
        good.replace("=251", "=NaN"),
        good.replace("=90", "=101"),
        good.replace("=90", "=-1"),
        good.replace("=Good", "=Dead"),
        good.replace("=1\n", "=0\n"),
        format!("{good}POWER_SUPPLY_TEMP=260\n"),
    ] {
        std::fs::write(b.join("uevent"), text).unwrap();
        assert!(read().battery.is_err())
    }
    std::fs::write(
        b.join("uevent"),
        good.replace("NAME=battery", "NAME=bq27545-battery"),
    )
    .unwrap();
    std::fs::rename(&b, b.with_file_name("bq27545-battery")).unwrap();
    assert!(read().battery.is_ok());
    std::fs::create_dir(&b).unwrap();
    std::fs::write(b.join("uevent"), good).unwrap();
    assert_eq!(read().battery, Err(Fault::Unstable));
    std::fs::remove_dir_all(root).unwrap()
}
#[test]
fn unknown_missing_and_malformed() {
    let mut m = Monitor::default();
    for fault in [Fault::MissingBattery, Fault::MissingCharger, Fault::Invalid] {
        let mut s = sample(5);
        if fault == Fault::MissingCharger {
            s.charger = Err(fault)
        } else {
            s.battery = Err(fault)
        }
        assert_eq!(step(&mut m, s), State::Fault(fault))
    }
    let mut s = sample(6);
    s.source = Source::Unknown;
    assert_eq!(step(&mut m, s), State::Unclassified);
    s.usb = Usb::Unknown;
    assert_eq!(step(&mut m, s), State::Unclassified)
}
#[test]
fn stale_future_repeat_and_gap() {
    let mut m = Monitor::default();
    assert_eq!(m.update(sample(10), 3011), State::Fault(Fault::Stale));
    assert_eq!(m.update(sample(20), 19), State::Fault(Fault::Stale));
    step(&mut m, sample(100));
    assert_eq!(step(&mut m, sample(100)), State::Fault(Fault::Stale));
    step(&mut m, sample(200));
    assert_eq!(step(&mut m, sample(5201)), State::Revalidating)
}
#[test]
fn invalid_thermal_and_recovery() {
    let mut m = Monitor::default();
    for t in [-10, 0, 49, 401, 900] {
        let mut s = sample(3);
        s.battery.as_mut().unwrap().decic = t;
        assert_eq!(step(&mut m, s), State::Fault(Fault::Temperature))
    }
    assert_eq!(step(&mut m, sample(5)), State::Revalidating);
    assert_eq!(step(&mut m, sample(10)), State::Observing)
}
#[test]
fn unplug_suspend_resume() {
    for (usb, want) in [
        (Usb::Suspended, State::Suspended),
        (Usb::Disconnected, State::Disconnected),
        (Usb::Enumerating, State::Unclassified),
    ] {
        let mut m = Monitor::default();
        step(&mut m, simulated(1));
        step(&mut m, simulated(2));
        let mut s = simulated(3);
        s.usb = usb;
        assert_eq!(step(&mut m, s), want);
        assert_eq!(step(&mut m, simulated(4)), State::Revalidating);
    }
}
#[test]
fn changed_contract() {
    let mut m = Monitor::default();
    step(&mut m, simulated(0));
    step(&mut m, simulated(1));
    let mut s = simulated(2);
    s.source = Source::Simulated {
        ua: 100000,
        epoch: 2,
    };
    assert_eq!(step(&mut m, s), State::Revalidating);
    for (ua, epoch) in [(0, 2), (u32::MAX, 2), (500000, 0)] {
        let mut s = simulated(3);
        s.source = Source::Simulated { ua, epoch };
        assert_eq!(step(&mut m, s), State::Fault(Fault::Capability))
    }
}
// Test-only actuator. This module is never linked into the target binary.
struct Mock {
    reported: Result<u32, &'static str>,
    calls: usize,
    latched: bool,
}
impl Mock {
    fn submit(
        &mut self,
        s: Sample,
        now: u64,
        requested: u32,
        m: &mut Monitor,
    ) -> Result<(), &'static str> {
        if self.latched || m.update(s, now) != State::SimulatedOnly {
            return Err("blocked");
        }
        let Source::Simulated { ua, .. } = s.source else {
            return Err("untrusted");
        };
        if requested > ua || !matches!(requested, 100000 | 500000) {
            return Err("unsupported");
        }
        self.calls += 1;
        if self.reported != Ok(requested) {
            self.latched = true;
            return Err(self.reported.err().unwrap_or("mismatch"));
        }
        Ok(())
    }
}
#[test]
fn mock_failure_and_mismatch() {
    for reported in [Err("write error"), Ok(100000), Err("crashed")] {
        let mut mock = Mock {
            reported,
            calls: 0,
            latched: false,
        };
        let mut m = Monitor::default();
        step(&mut m, simulated(1));
        assert!(mock.submit(simulated(2), 2, 500000, &mut m).is_err());
        assert!(mock.latched);
        assert_eq!(mock.submit(simulated(3), 3, 500000, &mut m), Err("blocked"));
        assert_eq!(mock.calls, 1);
    }
}
#[test]
fn mock_rejects_bad_requests() {
    let mut mock = Mock {
        reported: Ok(100000),
        calls: 0,
        latched: false,
    };
    let mut m = Monitor::default();
    step(&mut m, simulated(1));
    for (i, n) in [0, 1, 100001, 2400000, u32::MAX].into_iter().enumerate() {
        assert!(
            mock.submit(simulated(i as u64 + 2), i as u64 + 2, n, &mut m)
                .is_err()
        )
    }
    assert!(mock.submit(simulated(9), 4000, 100000, &mut m).is_err());
    assert!(mock.submit(sample(10), 10, 100000, &mut m).is_err());
    assert!(mock.submit(sample(11), 11, 100000, &mut m).is_err());
    assert_eq!(mock.calls, 0);
    step(&mut m, simulated(12));
    assert_eq!(mock.submit(simulated(13), 13, 100000, &mut m), Ok(()))
}
