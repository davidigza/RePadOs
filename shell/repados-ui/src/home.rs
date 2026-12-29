use super::{art, status::Status};
use repados_renderer::{sk::IntRect, *};
use std::io;
pub struct Home {
    pub(crate) base: Canvas,
    pub frame: Canvas,
    regular: Face,
    light: Face,
    pub(crate) last: Option<Status>,
}
impl Home {
    pub fn new() -> io::Result<Self> {
        let regular = Face::embedded(include_bytes!("../../../assets/fonts/Lato-Regular.ttf"))
            .map_err(io::Error::other)?;
        let light = Face::embedded(include_bytes!("../../../assets/fonts/Lato-Light.ttf"))
            .map_err(io::Error::other)?;
        let mut base = Canvas::new(1536, 2048)?;
        art::landscape(&mut base);
        let white = color(0xffffff, 255);
        regular.center(&mut base, "RePadOS", 143., 91., 44., white);
        for (i, label) in art::NAMES.iter().enumerate() {
            let x = 237. + (i % 4) as f32 * 354.;
            let y = 1160. + (i / 4) as f32 * 358.;
            art::icon(&mut base, i, x, y);
            regular.center(&mut base, label, x, y + 171., 48., white);
        }
        base.round(360., 1814., 816., 116., 58., &solid(0xe4eeff, 25));
        base.round(765., 1844., 3., 56., 1., &solid(0xffffff, 55));
        regular.center(&mut base, "CPU", 480., 1885., 35., color(0xbcc9ef, 255));
        regular.center(&mut base, "RAM", 857., 1885., 35., color(0xbcc9ef, 255));
        Ok(Self {
            frame: base.clone(),
            base,
            regular,
            light,
            last: None,
        })
    }
    pub fn update(&mut self, s: Status) -> Vec<IntRect> {
        let mut damage = vec![];
        let old = self.last.as_ref();
        let mut restore = |c: &mut Canvas, x, y, w, h| {
            let r = IntRect::from_xywh(x, y, w, h).unwrap();
            c.restore(&self.base, r);
            damage.push(r)
        };
        let c = &mut self.frame;
        let white = color(0xffffff, 255);
        if old.is_none_or(|o| o.clock != s.clock) {
            restore(c, 280, 130, 976, 320);
            self.light.center(c, &s.clock, 768., 425., 315., white);
        }
        if old.is_none_or(|o| o.date != s.date) {
            restore(c, 280, 450, 976, 110);
            self.regular.center(c, &s.date, 768., 522., 61., white);
        }
        if old.is_none_or(|o| o.battery != s.battery || o.charging() != s.charging()) {
            restore(c, 1210, 27, 290, 105);
            let text = s
                .battery
                .map(|b| format!("{b}%"))
                .unwrap_or_else(|| "—".into());
            self.regular.center(c, &text, 1322., 91., 42., white);
            c.round(1390., 59., 72., 36., 9., &solid(0xffffff, 95));
            c.round(1466., 69., 5., 16., 2., &solid(0xffffff, 190));
            if let Some(b) = s.battery {
                c.round(
                    1395.,
                    64.,
                    62. * b as f32 / 100.,
                    26.,
                    5.,
                    &solid(
                        if s.charging() {
                            0x65efbd
                        } else if b <= 15 {
                            0xff796f
                        } else {
                            0xffffff
                        },
                        255,
                    ),
                )
            }
        }
        if old.is_none_or(|o| o.cpu != s.cpu) {
            restore(c, 530, 1814, 225, 116);
            self.regular.center(c, &s.cpu, 623., 1886., 40., white);
        }
        if old.is_none_or(|o| o.memory != s.memory) {
            restore(c, 910, 1814, 291, 116);
            self.regular.center(c, &s.memory, 1032., 1886., 38., white);
        }
        if old.is_none() {
            damage = vec![c.bounds()]
        }
        self.last = Some(s);
        damage
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dirty_replay_matches_full() {
        let mut h = Home::new().unwrap();
        let mut s = Status::sample(true);
        assert_eq!(h.update(s.clone()), [h.frame.bounds()]);
        assert!(h.update(s.clone()).is_empty());
        let mut replay = h.frame.clone();
        s.battery = None;
        s.clock = "00:00".into();
        s.date = "Wednesday, September 30".into();
        s.memory = "—".into();
        let dirty = h.update(s.clone());
        assert_eq!(dirty.len(), 4);
        for r in dirty {
            replay.restore(&h.frame, r)
        }
        let mut full = Home::new().unwrap();
        full.update(s);
        assert!(full.frame.0.data() == replay.0.data());
    }
}
