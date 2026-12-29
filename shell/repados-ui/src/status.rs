use repados_power::{Battery, Charge, Charger};
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(Clone, PartialEq)]
pub struct Status {
    pub clock: String,
    pub date: String,
    pub battery: Option<u8>,
    pub gauge: Option<Battery>,
    pub charger: Option<Charger>,
    pub cpu: String,
    pub memory: String,
}
fn battery(root: &Path) -> Option<u8> {
    root.read_dir().ok()?.flatten().find_map(|s| {
        let p = s.path();
        if fs::read_to_string(p.join("type")).ok()?.trim() != "Battery" {
            return None;
        }
        fs::read_to_string(p.join("capacity"))
            .ok()?
            .trim()
            .parse::<u8>()
            .ok()
            .filter(|n| *n <= 100)
    })
}
fn memory(info: &str) -> Option<String> {
    let get = |key: &str| {
        info.lines()
            .find_map(|line| line.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()
    };
    let total = get("MemTotal:")?;
    let used = total.checked_sub(get("MemAvailable:")?)?;
    Some(format!("{} / {} MiB", used / 1024, total / 1024))
}
fn clock() -> Option<(String, String)> {
    let now = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs()).ok()?;
    let mut tm = std::mem::MaybeUninit::uninit();
    // SAFETY: localtime_r initializes the record on success.
    let t = unsafe {
        if libc::localtime_r(&now, tm.as_mut_ptr()).is_null() {
            return None;
        }
        tm.assume_init()
    };
    let day = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ][t.tm_wday as usize];
    let month = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ][t.tm_mon as usize];
    Some((
        format!("{:02}:{:02}", t.tm_hour, t.tm_min),
        format!("{day}, {month} {}", t.tm_mday),
    ))
}
impl Status {
    pub fn charging(&self) -> bool {
        self.gauge
            .is_some_and(|b| b.status == Charge::Charging && b.ua > 0)
    }
    pub fn power_rows(&self) -> [String; 3] {
        let charge = match self.gauge {
            Some(b) if self.charging() => format!("Cargando · {} %", b.percent),
            Some(b) if b.status == Charge::Discharging && b.ua <= 0 => {
                format!("Descarga · {} %", b.percent)
            }
            Some(b) if b.status == Charge::Full => format!("Completa · {} %", b.percent),
            Some(b) if b.status == Charge::Idle => format!("En espera · {} %", b.percent),
            _ => self
                .battery
                .map(|b| format!("{b} % · Sin estado"))
                .unwrap_or_else(|| "Sin datos".into()),
        };
        let gauge = self
            .gauge
            .map(|b| format!("{:.1} °C   /   {:+} mA", b.decic as f32 / 10., b.ua / 1000))
            .unwrap_or_else(|| "Sin datos".into());
        let limit = self
            .charger
            .map(|c| format!("{} mA", c.limit_ua / 1000))
            .unwrap_or_else(|| "No detectado".into());
        [charge, gauge, limit]
    }
    pub fn sample(demo: bool) -> Self {
        if demo {
            return Self {
                clock: "18:42".into(),
                date: "Sunday, December 27".into(),
                battery: Some(84),
                gauge: Some(Battery {
                    percent: 84,
                    status: Charge::Discharging,
                    decic: 251,
                    ua: -576000,
                    uv: 4152000,
                }),
                charger: Some(Charger {
                    limit_ua: 100000,
                    ceiling_ua: 3150000,
                }),
                cpu: "3 cores".into(),
                memory: "318 / 1928 MiB".into(),
            };
        }
        let (clock, date) = clock().unwrap_or_else(|| ("--:--".into(), "Time unavailable".into()));
        let cpu = std::thread::available_parallelism()
            .map(|n| format!("{n} cores"))
            .unwrap_or_else(|_| "—".into());
        let root = Path::new("/sys/class/power_supply");
        let gauge = repados_power::battery(root).ok();
        Self {
            clock,
            date,
            battery: gauge.map(|g| g.percent).or_else(|| battery(root)),
            gauge,
            charger: repados_power::charger(root).ok(),
            cpu,
            memory: fs::read_to_string("/proc/meminfo")
                .ok()
                .and_then(|s| memory(&s))
                .unwrap_or_else(|| "—".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_data() {
        assert_eq!(
            memory("MemAvailable: 1024 kB\nMemTotal: 3072 kB").as_deref(),
            Some("2 / 3 MiB")
        );
        assert_eq!(memory("MemTotal: 1 kB\nMemAvailable: 2 kB"), None);
        let root = std::env::temp_dir().join(format!("repados-power-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let p = root.join("supply");
        fs::create_dir(&p).unwrap();
        fs::write(p.join("type"), "Battery\n").unwrap();
        for (s, expected) in [
            ("101", None),
            ("bad", None),
            ("0", Some(0)),
            ("93\n", Some(93)),
        ] {
            fs::write(p.join("capacity"), s).unwrap();
            assert_eq!(battery(&root), expected)
        }
        fs::remove_dir_all(root).unwrap()
    }
}
