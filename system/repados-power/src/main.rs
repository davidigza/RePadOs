use repados_power::*;
use std::{
    io,
    path::PathBuf,
    time::{Duration, Instant},
};
fn main() -> io::Result<()> {
    let mut root = PathBuf::from("/sys/class");
    let mut args = std::env::args().skip(1);
    let mut watch = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--mock" => {
                root = args
                    .next()
                    .ok_or_else(|| io::Error::other("missing fixture path"))?
                    .into()
            }
            "--dry-run" | "--once" => {}
            "--watch" => watch = true,
            _ => {
                return Err(io::Error::other(
                    "observation only: --dry-run [--watch] [--mock DIR]",
                ));
            }
        }
    }
    let start = Instant::now();
    let clock = || -> io::Result<u64> {
        if root == std::path::Path::new("/sys/class") {
            let text = std::fs::read_to_string("/proc/uptime")?;
            let uptime = text
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v >= 0.)
                .ok_or_else(|| io::Error::other("invalid uptime"))?;
            Ok((uptime * 1000.) as u64)
        } else {
            Ok(start.elapsed().as_millis() as u64)
        }
    };
    let mut policy = History::default();
    loop {
        let s = Sample::read(&root, clock()?);
        println!("{}", record(s, policy.observe(s, clock()?)));
        if !watch {
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(2))
    }
}
