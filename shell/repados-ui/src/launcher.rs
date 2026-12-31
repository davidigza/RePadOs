use crate::{Home, Status, art, input::Action};
use repados_renderer::*;
use std::io;

fn playback_name(name: &str) -> bool {
    let Some((card, device)) = name
        .strip_prefix("pcmC")
        .and_then(|n| n.strip_suffix('p'))
        .and_then(|n| n.split_once('D'))
    else {
        return false;
    };
    [card, device]
        .iter()
        .all(|n| !n.is_empty() && n.bytes().all(|ch| ch.is_ascii_digit()))
}

fn center(i: usize) -> (i32, i32) {
    (237 + 354 * (i % 4) as i32, 1160 + 358 * (i / 4) as i32)
}
struct Shell {
    home: Home,
    face: Face,
    selected: usize,
    open: bool,
    pressed: Option<usize>,
    touch: bool,
    rows: Option<[String; 5]>,
}
impl Shell {
    fn new(touch: bool) -> io::Result<Self> {
        Ok(Self {
            home: Home::new()?,
            face: Face::embedded(include_bytes!("../../../assets/fonts/Lato-Regular.ttf"))
                .map_err(io::Error::other)?,
            selected: 7,
            open: false,
            pressed: None,
            touch,
            rows: None,
        })
    }
    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        if self.open {
            return ((x - 768).abs() < 275 && (y - 1730).abs() < 75).then_some(8);
        }
        (0..8).find(|&i| {
            let (a, b) = center(i);
            (x - a).abs() <= 122 && (b - 120..=b + 180).contains(&y)
        })
    }
    fn action(&mut self, a: Action) {
        match a {
            Action::Next | Action::Previous if !self.open => {
                self.pressed = None;
                self.selected = (self.selected + if a == Action::Next { 1 } else { 7 }) % 8
            }
            Action::Home => {
                self.open = !self.open;
                self.pressed = None
            }
            Action::Down(x, y) => {
                self.pressed = self.hit(x, y);
                if let Some(i @ 0..8) = self.pressed {
                    self.selected = i
                }
            }
            Action::Up(x, y) => {
                if let Some(i) = self.pressed.take()
                    && self.hit(x, y) == Some(i)
                {
                    self.open = !self.open
                }
            }
            Action::ReturnHome => {
                self.pressed = None;
                self.open = false
            }
            Action::Cancel => self.pressed = None,
            _ => {}
        }
    }
    fn dispatch(&mut self, a: Action, d: &mut impl Display, s: &Status) -> io::Result<()> {
        let was_open = self.open;
        let old = (self.selected, self.pressed, self.open);
        self.action(a);
        if old == (self.selected, self.pressed, self.open) {
            return Ok(());
        }
        // While staying on the home screen only redraw the two affected tiles.
        if !self.open && !was_open {
            let mut damage = Vec::with_capacity(2);
            for i in [old.0, self.selected] {
                let (x, y) = center(i);
                let r = sk::IntRect::from_xywh(x - 145, y - 145, 290, 290).unwrap();
                if !damage.contains(&r) {
                    self.home.frame.restore(&self.home.base, r);
                    damage.push(r)
                }
            }
            self.draw_selection();
            return d.present(&self.home.frame, &damage);
        }
        if !was_open && self.open {
            let (x, y) = center(self.selected);
            let area = sk::IntRect::from_xywh(x - 145, y - 145, 290, 290).unwrap();
            for r in [114., 125., 136.] {
                let start = std::time::Instant::now();
                self.home.frame.round(
                    x as f32 - r,
                    y as f32 - r,
                    2. * r,
                    2. * r,
                    60.,
                    &solid(0xffffff, 40),
                );
                d.present(&self.home.frame, &[area])?;
                std::thread::sleep(
                    std::time::Duration::from_millis(24).saturating_sub(start.elapsed()),
                );
            }
        }
        self.paint(d, s.clone(), true)
    }
    fn paint(&mut self, d: &mut impl Display, s: Status, full: bool) -> io::Result<()> {
        let c = &mut self.home.frame;
        let f = &self.face;
        let white = color(0xffffff, 255);
        let muted = color(0xbcc9ef, 255);
        if self.open {
            let surface = gradient(
                0.,
                2048.,
                &[(0., 0x202e57), (0.5, 0x141e41), (1., 0x090f29)],
            );
            if !full && self.selected != 7 {
                return Ok(());
            }
            if full {
                c.rect(0., 0., 1536., 2048., &surface);
            }
            let i = self.selected;
            let system = i == 7;
            if full {
                art::icon(c, i, 768., 348.);
                f.center(
                    c,
                    if system { "Sistema" } else { art::NAMES[i] },
                    768.,
                    602.,
                    100.,
                    white,
                );
            }
            if system {
                if full {
                    f.center(
                        c,
                        if cfg!(feature = "alpha") {
                            "RePadOS 0.2.0 Alpha   /   Panel local"
                        } else {
                            "RePadOS 0.1.5    /    iPad Air 2"
                        },
                        768.,
                        695.,
                        46.,
                        muted,
                    );
                }
                let mut damage = vec![];
                let [charge, gauge, limit] = s.power_rows();
                let values = [s.cpu.clone(), s.memory.clone(), charge, gauge, limit];
                for (j, (k, v)) in [
                    ("CPU", values[0].as_str()),
                    ("RAM", values[1].as_str()),
                    ("Batería", values[2].as_str()),
                    ("Temp. / corriente", values[3].as_str()),
                    ("Límite de entrada", values[4].as_str()),
                    (
                        "Entrada",
                        if self.touch {
                            "Multitáctil"
                        } else {
                            "Botones"
                        },
                    ),
                    ("Pantalla", "1536 × 2048"),
                ]
                .iter()
                .enumerate()
                {
                    let y = 766. + j as f32 * 121.;
                    if !full {
                        if j >= values.len()
                            || self.rows.as_ref().is_some_and(|old| old[j] == values[j])
                        {
                            continue;
                        }
                        c.rect(202., y, 1132., 106., &surface);
                        damage.push(sk::IntRect::from_xywh(202, y as i32, 1132, 106).unwrap());
                    }
                    c.round(202., y, 1132., 106., 29., &solid(0xffffff, 23));
                    f.center(c, k, 449., y + 68., 44., muted);
                    f.center(c, v, 994., y + 68., 45., white)
                }
                self.rows = Some(values);
                if !full {
                    return if damage.is_empty() {
                        Ok(())
                    } else {
                        d.present(c, &damage)
                    };
                }
            } else if cfg!(feature = "multimedia") && i == 4 {
                f.center(
                    c,
                    "Multimedia Alpha 1   /   Diagnóstico local",
                    768.,
                    700.,
                    46.,
                    muted,
                );
                let playback = std::fs::read_dir("/dev/snd")
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|e| playback_name(&e.file_name().to_string_lossy()));
                for (j, (name, present)) in [
                    (
                        "Pantalla DRM",
                        std::path::Path::new("/dev/dri/card0").exists(),
                    ),
                    ("Multitáctil", self.touch),
                    ("Salida ALSA", playback),
                    (
                        "Chrome",
                        std::path::Path::new("/usr/bin/google-chrome-stable").is_file(),
                    ),
                    ("Weston", std::path::Path::new("/usr/bin/weston").is_file()),
                ]
                .iter()
                .enumerate()
                {
                    let y = 820. + j as f32 * 128.;
                    let label = if *present { "Detectado" } else { "Ausente" };
                    c.round(202., y, 1132., 106., 29., &solid(0xffffff, 23));
                    f.center(c, name, 480., y + 68., 44., muted);
                    f.center(c, label, 1024., y + 68., 44., white);
                }
                f.center(
                    c,
                    "La detección no acredita reproducción",
                    768.,
                    1540.,
                    40.,
                    muted,
                );
            } else {
                f.center(c, "Aplicación en desarrollo", 768., 990., 60., muted)
            }
            c.round(
                506.,
                1660.,
                524.,
                140.,
                70.,
                &solid(0x4674fc, if self.pressed.is_some() { 155 } else { 255 }),
            );
            f.center(c, "Volver al inicio", 768., 1749., 53., white);
            return d.present(c, &[c.bounds()]);
        }
        if full {
            c.restore(&self.home.base, c.bounds());
            self.home.last = None;
        }
        let mut damage = self.home.update(s);
        if full {
            self.draw_selection();
            let c = &mut self.home.frame;
            self.face.center(
                c,
                if self.touch {
                    "Toca para abrir    ·    Desliza para cambiar"
                } else {
                    "Volumen − / +     Cambiar       ·       Inicio     Abrir o volver"
                },
                768.,
                1772.,
                38.,
                white,
            );
            damage = vec![c.bounds()]
        }
        if damage.is_empty() {
            Ok(())
        } else {
            d.present(&self.home.frame, &damage)
        }
    }
    fn draw_selection(&mut self) {
        let c = &mut self.home.frame;
        let (x, y) = center(self.selected);
        let (x, y) = (x as f32, y as f32);
        c.round(x - 117., y - 117., 234., 234., 60., &solid(0xffffff, 235));
        art::icon(c, self.selected, x, y);
        if self.pressed.is_some() {
            c.round(x - 106., y - 106., 212., 212., 51., &solid(0x0d1832, 100))
        }
    }
}
pub fn demo(mut d: impl Display, system: bool) -> io::Result<()> {
    let mut shell = Shell::new(false)?;
    if system {
        shell.action(Action::Home)
    }
    shell.paint(&mut d, Status::sample(true), true)
}
#[cfg(target_os = "linux")]
pub fn run(mut d: impl Display, smoke: bool) -> io::Result<()> {
    use crate::input::linux::*;
    use std::time::{Duration, Instant};
    if d.size() != (1536, 2048) {
        return Err(io::Error::other("expected J81 portrait"));
    }
    let mut inputs = discover()?;
    let mut shell = Shell::new(inputs.iter().any(|i| i.has_touch()))?;
    let mut sample = Status::sample(false);
    shell.paint(&mut d, sample.clone(), true)?;
    if smoke {
        for a in [
            Action::Down(1299, 1518),
            Action::Up(1299, 1518),
            Action::Home,
        ] {
            shell.dispatch(a, &mut d, &sample)?;
            eprintln!("synthetic {a:?}: open={}", shell.open);
            std::thread::sleep(Duration::from_millis(650));
        }
        return Ok(());
    }
    let mut next = Instant::now() + Duration::from_secs(5);
    loop {
        let actions = poll(
            &mut inputs,
            next.saturating_duration_since(Instant::now()).as_millis() as i32,
        )?;
        for a in actions {
            shell.dispatch(a, &mut d, &sample)?;
            eprintln!("tile={} open={}", shell.selected, shell.open);
        }
        if Instant::now() >= next {
            let fresh = Status::sample(false);
            if fresh != sample {
                sample = fresh;
                shell.paint(&mut d, sample.clone(), false)?
            }
            next = Instant::now() + Duration::from_secs(5)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playback_nodes() {
        assert!(playback_name("pcmC1D0p"));
        for node in ["controlC0", "pcmC0D0c", "pcmC0D1", "pcmCDp", "timer"] {
            assert!(!playback_name(node));
        }
    }

    #[test]
    fn settings() {
        let mut s = Shell::new(true).unwrap();
        s.action(Action::Down(1299, 1518));
        s.action(Action::Cancel);
        s.action(Action::Up(1299, 1518));
        assert!(!s.open);
        s.action(Action::Down(1299, 1518));
        s.action(Action::Up(1299, 1518));
        assert!(s.open);
        s.action(Action::Down(768, 1730));
        s.action(Action::Up(768, 1730));
        assert!(!s.open);
        s.action(Action::Next);
        assert_eq!(s.selected, 0);
        s.action(Action::Previous);
        assert_eq!(s.selected, 7);
    }
}

#[cfg(test)]
mod presentation {
    use super::*;
    #[cfg(feature = "multimedia")]
    #[test]
    fn cinema_touch_and_return() {
        let mut s = Shell::new(true).unwrap();
        s.action(Action::Down(237, 1518));
        s.action(Action::Up(237, 1518));
        assert!(s.open && s.selected == 4);
        let mut d = Replay(Canvas::new(1536, 2048).unwrap(), 0);
        s.paint(&mut d, Status::sample(true), true).unwrap();
        s.action(Action::Down(768, 1730));
        s.action(Action::Up(768, 1730));
        assert!(!s.open);
    }

    struct Replay(Canvas, usize);
    impl Display for Replay {
        fn size(&self) -> (u32, u32) {
            (1536, 2048)
        }
        fn present(&mut self, c: &Canvas, damage: &[sk::IntRect]) -> io::Result<()> {
            self.1 = 0;
            for r in damage {
                self.0.restore(c, *r);
                self.1 += (r.width() * r.height()) as usize;
            }
            Ok(())
        }
    }
    #[test]
    fn gesture_lifecycle_and_damage() {
        let mut s = Shell::new(true).unwrap();
        let mut d = Replay(Canvas::new(1536, 2048).unwrap(), 0);
        let mut data = Status::sample(true);
        s.paint(&mut d, data.clone(), true).unwrap();
        for a in [
            Action::Next,
            Action::Down(1299, 1518),
            Action::Cancel,
            Action::Previous,
            Action::Next,
        ] {
            s.dispatch(a, &mut d, &data).unwrap();
            assert!(d.1 <= 290 * 290 * 2);
            let mut reference = Shell::new(true).unwrap();
            reference.selected = s.selected;
            reference.pressed = s.pressed;
            let mut other = Replay(Canvas::new(1536, 2048).unwrap(), 0);
            reference.paint(&mut other, data.clone(), true).unwrap();
            assert!(d.0.0.data() == other.0.0.data())
        }
        s.action(Action::Home);
        s.paint(&mut d, data.clone(), true).unwrap();
        data.memory = "128 / 1928 MiB".into();
        s.paint(&mut d, data.clone(), false).unwrap();
        assert_eq!(d.1, 1132 * 106);
        let old = d.0.clone();
        s.paint(&mut d, data, true).unwrap();
        assert!(old.0.data() == d.0.0.data());
        s.action(Action::ReturnHome);
        assert!(!s.open);
        s.action(Action::ReturnHome);
        assert!(!s.open);
    }
    #[test]
    fn power_is_observed_not_inferred() {
        let mut s = Status::sample(true);
        assert!(!s.charging());
        s.gauge.as_mut().unwrap().status = repados_power::Charge::Charging;
        assert!(!s.charging());
        s.gauge.as_mut().unwrap().ua = 150000;
        assert!(s.charging());
        s.charger = None;
        assert_eq!(s.power_rows()[2], "No detectado");
        s.gauge = None;
        assert!(!s.charging());
    }
}

/// Preview-only navigation adapter. The caller owns the graphics session.
pub struct OfflineHome(Shell);
impl OfflineHome {
    pub fn new_preview() -> io::Result<Self> {
        Ok(Self(Shell::new(true)?))
    }
    pub fn tap(&mut self, x: i32, y: i32) -> bool {
        if self.0.open {
            return false;
        }
        self.0.action(Action::Down(x, y));
        self.0.action(Action::Up(x, y));
        self.0.open && self.0.selected == 7
    }
    pub fn return_home(&mut self, d: &mut impl Display) -> io::Result<()> {
        self.0.action(Action::ReturnHome);
        self.0.paint(d, Status::sample(true), true)
    }
}
