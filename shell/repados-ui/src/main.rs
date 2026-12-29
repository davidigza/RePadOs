use repados_renderer::{Canvas, Display, Layout, Preview, sk::IntRect};
use repados_ui::motion;
use repados_ui::{Home, Status, launcher};

/// Exercise the production pixel conversion and row grouping without a device.
struct MemoryDisplay {
    pixels: Vec<u8>,
    scratch: Vec<u8>,
}
impl Display for MemoryDisplay {
    fn size(&self) -> (u32, u32) {
        (1536, 2048)
    }
    fn present(&mut self, c: &Canvas, damage: &[IntRect]) -> io::Result<()> {
        let layout = Layout {
            w: 1536,
            h: 2048,
            x: 0,
            y: 0,
            stride: 6144,
            bytes: self.pixels.len() as u32,
        };
        layout.transfer(c, damage, &mut self.scratch, |offset, b| {
            let i = offset as usize;
            self.pixels[i..i + b.len()].copy_from_slice(b);
            Ok(())
        })?;
        std::hint::black_box(&self.pixels);
        Ok(())
    }
}

use std::{
    io,
    time::{Duration, Instant},
};
fn run(mut d: impl Display, watch: bool, demo: bool, n: usize) -> io::Result<()> {
    if d.size() != (1536, 2048) {
        return Err(io::Error::other("home layout requires 1536x2048 portrait"));
    }
    let mut render = Duration::ZERO;
    let mut transfer = Duration::ZERO;
    let snapshot = Status::sample(demo);
    for _ in 0..n {
        let start = Instant::now();
        let mut home = Home::new()?;
        let dirty = home.update(snapshot.clone());
        render += start.elapsed();
        let start = Instant::now();
        d.present(&home.frame, &dirty)?;
        transfer += start.elapsed();
        if watch {
            loop {
                std::thread::sleep(Duration::from_secs(5));
                let dirty = home.update(Status::sample(false));
                if !dirty.is_empty() {
                    d.present(&home.frame, &dirty)?
                }
            }
        }
    }
    eprintln!(
        "full frames={n} mean render={:.3} ms mean present={:.3} ms",
        render.as_secs_f64() * 1000. / n as f64,
        transfer.as_secs_f64() * 1000. / n as f64
    );
    Ok(())
}
fn main() -> io::Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [mode, path] if mode == "--home-demo" || mode == "--system-demo" => {
            launcher::demo(Preview(path.into()), mode == "--system-demo")
        }
        #[cfg(target_os = "linux")]
        [mode] if mode == "--launcher" || mode == "--smoke" => launcher::run(
            repados_renderer::fb::Framebuffer::open()?,
            mode == "--smoke",
        ),
        [mode, path] if mode == "--preview" || mode == "--demo" => {
            run(Preview(path.into()), false, mode == "--demo", 1)
        }
        #[cfg(target_os = "linux")]
        [mode] if mode == "--fb" || mode == "--once" => run(
            repados_renderer::fb::Framebuffer::open()?,
            mode == "--fb",
            false,
            1,
        ),
        [mode, count]
            if matches!(
                mode.as_str(),
                "--bench-fb"
                    | "--bench-memory"
                    | "--motion-memory"
                    | "--motion-fb"
                    | "--clock-memory"
                    | "--clock-fb"
            ) =>
        {
            let n = count
                .parse()
                .ok()
                .filter(|n| (1..=1000).contains(n))
                .ok_or_else(|| io::Error::other("expected 1..1000"))?;
            let clock = mode.starts_with("--clock-");
            let partial = clock || mode.starts_with("--motion-");
            if mode.ends_with("-memory") {
                let d = MemoryDisplay {
                    pixels: vec![0; 12582912],
                    scratch: Vec::new(),
                };
                return if partial {
                    motion::run(d, n, clock)
                } else {
                    run(d, false, true, n)
                };
            }
            #[cfg(target_os = "linux")]
            {
                let d = repados_renderer::fb::Framebuffer::open()?;
                if partial {
                    motion::run(d, n, clock)
                } else {
                    run(d, false, false, n)
                }
            }
            #[cfg(not(target_os = "linux"))]
            Err(io::Error::other("framebuffer requires Linux"))
        }
        _ => Err(io::Error::other(
            "use --launcher | --smoke | --home-demo PATH.png | --system-demo PATH.png | --preview PATH.png | --demo PATH.png | --{bench,clock,motion}-memory N | Linux: --once | --fb | --{bench,clock,motion}-fb N",
        )),
    }
}
