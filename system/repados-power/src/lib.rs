//! Observation only. No transport for changing a power supply.
use std::{collections::BTreeMap, fs, path::Path};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    MissingBattery,
    MissingCharger,
    Invalid,
    Unhealthy,
    Temperature,
    Stale,
    Unstable,
    Capability,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usb {
    Disconnected,
    Suspended,
    Configured,
    Enumerating,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Charge {
    Charging,
    Discharging,
    Full,
    Idle,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub decic: i32,
    pub uv: i32,
    pub ua: i32,
    pub status: Charge,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Charger {
    pub limit_ua: u32,
    pub ceiling_ua: u32,
}
type Fields<'a> = BTreeMap<&'a str, &'a str>;
fn fields<'a>(s: &'a str, name: &str, kind: &str) -> Result<Fields<'a>, Fault> {
    let mut map = Fields::new();
    for l in s.lines().filter_map(|l| l.strip_prefix("POWER_SUPPLY_")) {
        let (k, v) = l.split_once('=').ok_or(Fault::Invalid)?;
        if let Some(old) = map.insert(k, v)
            && (k != "TYPE" || old != v)
        {
            return Err(Fault::Invalid);
        }
    }
    if map.get("NAME") != Some(&name) || map.get("TYPE") != Some(&kind) {
        return Err(Fault::Invalid);
    }
    Ok(map)
}
fn number<T: std::str::FromStr>(f: &Fields, key: &str) -> Result<T, Fault> {
    f.get(key)
        .and_then(|v| v.parse().ok())
        .ok_or(Fault::Invalid)
}
pub fn battery(root: &Path) -> Result<Battery, Fault> {
    let mut found = None;
    for name in ["battery", "bq27545-battery"] {
        let s = match fs::read_to_string(root.join(name).join("uevent")) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err(Fault::Invalid),
        };
        if found.is_some() {
            return Err(Fault::Unstable);
        }
        let f = fields(&s, name, "Battery")?;
        if f.get("PRESENT") != Some(&"1") || f.get("HEALTH") != Some(&"Good") {
            return Err(Fault::Unhealthy);
        }
        let status = match f.get("STATUS").copied() {
            Some("Charging") => Charge::Charging,
            Some("Discharging") => Charge::Discharging,
            Some("Full") => Charge::Full,
            Some("Not charging") => Charge::Idle,
            _ => return Err(Fault::Invalid),
        };
        let b = Battery {
            percent: number(&f, "CAPACITY")?,
            decic: number(&f, "TEMP")?,
            uv: number(&f, "VOLTAGE_NOW")?,
            ua: number(&f, "CURRENT_NOW")?,
            status,
        };
        if b.percent > 100
            || !(-500..=1000).contains(&b.decic)
            || !(1..=6000000).contains(&b.uv)
            || !(-10000000..=10000000).contains(&b.ua)
        {
            return Err(Fault::Invalid);
        }
        found = Some(b);
    }
    found.ok_or(Fault::MissingBattery)
}
pub fn charger(root: &Path) -> Result<Charger, Fault> {
    let name = "j81-d2207-charger";
    let s =
        fs::read_to_string(root.join(name).join("uevent")).map_err(|_| Fault::MissingCharger)?;
    let f = fields(&s, name, "USB")?;
    let c = Charger {
        limit_ua: number(&f, "INPUT_CURRENT_LIMIT")?,
        ceiling_ua: number(&f, "CONSTANT_CHARGE_CURRENT_MAX")?,
    };
    if !(75000..=3262000).contains(&c.limit_ua) || !(1..=3150000).contains(&c.ceiling_ua) {
        return Err(Fault::Invalid);
    }
    Ok(c)
}
fn usb(root: &Path) -> Usb {
    let Ok(s) = fs::read_to_string(root.join("udc/20c100000.usbdev/state")) else {
        return Usb::Unknown;
    };
    match s.trim() {
        "not attached" => Usb::Disconnected,
        "suspended" => Usb::Suspended,
        "configured" => Usb::Configured,
        "attached" | "powered" | "default" | "addressed" => Usb::Enumerating,
        _ => Usb::Unknown,
    }
}
// A descriptor, speed, or register value cannot construct a negotiated grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Unknown,
    UsbData,
    Simulated { ua: u32, epoch: u64 },
}
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub at_ms: u64,
    pub usb: Usb,
    pub source: Source,
    pub battery: Result<Battery, Fault>,
    pub charger: Result<Charger, Fault>,
}
impl Sample {
    pub fn read(root: &Path, at_ms: u64) -> Self {
        let before = usb(root);
        let supplies = root.join("power_supply");
        let b = battery(&supplies);
        let c = charger(&supplies);
        let after = usb(root);
        let link = if before == after { after } else { Usb::Unknown };
        Self {
            at_ms,
            usb: link,
            source: if link == Usb::Configured {
                Source::UsbData
            } else {
                Source::Unknown
            },
            battery: b,
            charger: c,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Starting,
    Disconnected,
    Suspended,
    Revalidating,
    Unclassified,
    Observing,
    SimulatedOnly,
    Fault(Fault),
}
pub struct Monitor {
    pub state: State,
    previous: Option<(u64, Usb, Source)>,
}
impl Default for Monitor {
    fn default() -> Self {
        Self {
            state: State::Starting,
            previous: None,
        }
    }
}
impl Monitor {
    pub fn update(&mut self, s: Sample, now: u64) -> State {
        let prev = self.previous.take();
        let result = (|| {
            if now.checked_sub(s.at_ms).is_none_or(|age| age > 3000)
                || prev.is_some_and(|(t, _, _)| s.at_ms <= t)
            {
                return Err(Fault::Stale);
            }
            match s.usb {
                Usb::Disconnected => return Ok(State::Disconnected),
                Usb::Suspended => return Ok(State::Suspended),
                _ => {}
            }
            let b = s.battery?;
            s.charger?;
            if !(50..=400).contains(&b.decic) {
                return Err(Fault::Temperature);
            }
            if !(3200000..=4350000).contains(&b.uv) || !(-3000000..=3000000).contains(&b.ua) {
                return Err(Fault::Invalid);
            }
            if s.usb != Usb::Configured || s.source == Source::Unknown {
                return Ok(State::Unclassified);
            }
            if let Source::Simulated { ua, epoch } = s.source
                && (!(1..=3262000).contains(&ua) || epoch == 0)
            {
                return Err(Fault::Capability);
            }
            self.previous = Some((s.at_ms, s.usb, s.source));
            if prev
                .is_none_or(|(t, link, src)| link != s.usb || src != s.source || s.at_ms - t > 5000)
            {
                return Ok(State::Revalidating);
            }
            Ok(if s.source == Source::UsbData {
                State::Observing
            } else {
                State::SimulatedOnly
            })
        })();
        self.state = result.unwrap_or_else(State::Fault);
        self.state
    }
}
fn json_number<T: ToString>(v: Option<T>) -> String {
    v.map(|n| n.to_string()).unwrap_or("null".into())
}
pub fn record(s: Sample, state: State) -> String {
    let b = s.battery.ok();
    let c = s.charger.ok();
    format!(
        r#"{{"boot_ms":{},"state":"{:?}","usb":"{:?}","source":"{:?}","battery":"{}","capacity_pct":{},"temp_decic":{},"battery_uv":{},"battery_ua":{},"input_limit_ua":{},"ceiling_ua":{},"authorized_ua":null,"dry_run":true}}"#,
        s.at_ms,
        state,
        s.usb,
        s.source,
        b.map(|b| b.status)
            .as_ref()
            .map_or("Unknown".to_owned(), |v| format!("{v:?}"))
            .as_str(),
        json_number(b.map(|b| b.percent)),
        json_number(b.map(|b| b.decic)),
        json_number(b.map(|b| b.uv)),
        json_number(b.map(|b| b.ua)),
        json_number(c.map(|c| c.limit_ua)),
        json_number(c.map(|c| c.ceiling_ua))
    )
}

/// Process-local history, at most 60 observations. Never persisted to storage.
#[derive(Default)]
pub struct History {
    monitor: Monitor,
    samples: std::collections::VecDeque<(Sample, State)>,
}
impl History {
    pub fn observe(&mut self, s: Sample, now: u64) -> State {
        let state = self.monitor.update(s, now);
        if self.samples.len() == 60 {
            self.samples.pop_front();
        }
        self.samples.push_back((s, state));
        state
    }
    pub fn recent(&self, now: u64) -> Option<(Sample, State)> {
        self.samples
            .back()
            .copied()
            .filter(|(s, _)| now.checked_sub(s.at_ms).is_some_and(|age| age <= 3000))
    }
}
#[test]
fn history_expires_and_evicts() {
    let mut h = History::default();
    let mut s = Sample::read(Path::new("../../tests/fixtures/phase33"), 0);
    assert!(s.battery.unwrap().ua < 0);
    for t in 0..100 {
        s.at_ms = t;
        h.observe(s, t);
    }
    assert_eq!(h.samples.len(), 60);
    assert_eq!(h.samples.front().unwrap().0.at_ms, 40);
    assert!(h.recent(98).is_none() && h.recent(3100).is_none() && h.recent(3099).is_some());
}
