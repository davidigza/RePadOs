use ab_glyph::{Font, FontRef, ScaleFont, point};
use sk::*;
use std::io;
pub use tiny_skia as sk;

#[cfg(target_os = "linux")]
pub mod fb;

pub trait Display {
    fn size(&self) -> (u32, u32);
    fn present(&mut self, frame: &Canvas, damage: &[IntRect]) -> io::Result<()>;
}
pub struct Preview(pub std::path::PathBuf);
impl Display for Preview {
    fn size(&self) -> (u32, u32) {
        (1536, 2048)
    }
    fn present(&mut self, c: &Canvas, _: &[IntRect]) -> io::Result<()> {
        c.0.save_png(&self.0).map_err(io::Error::other)
    }
}
pub fn color(rgb: u32, alpha: u8) -> Color {
    Color::from_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, alpha)
}
pub fn solid(rgb: u32, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color(rgb, a));
    p
}
pub fn gradient(y: f32, end: f32, stops: &[(f32, u32)]) -> Paint<'static> {
    let shader = LinearGradient::new(
        Point::from_xy(0., y),
        Point::from_xy(0., end),
        stops
            .iter()
            .map(|&(t, c)| GradientStop::new(t, color(c, 255)))
            .collect(),
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap_or(Shader::SolidColor(Color::BLACK));
    Paint {
        shader,
        ..Default::default()
    }
}

#[derive(Clone)]
pub struct Canvas(pub Pixmap);
impl Canvas {
    pub fn new(w: u32, h: u32) -> io::Result<Self> {
        if u64::from(w) * u64::from(h) > 8_388_608 {
            return Err(io::Error::other("surface too large"));
        }
        Pixmap::new(w, h)
            .map(Self)
            .ok_or_else(|| io::Error::other("invalid surface"))
    }
    pub fn bounds(&self) -> IntRect {
        IntRect::from_xywh(0, 0, self.0.width(), self.0.height()).unwrap()
    }
    pub fn fill(&mut self, path: &Path, p: &Paint) {
        self.0
            .fill_path(path, p, FillRule::Winding, Transform::identity(), None)
    }
    pub fn stroke(&mut self, path: &Path, width: f32, p: &Paint) {
        self.0.stroke_path(
            path,
            p,
            &Stroke {
                width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            },
            Transform::identity(),
            None,
        )
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, p: &Paint) {
        if let Some(r) = Rect::from_xywh(x, y, w, h) {
            self.0.fill_rect(r, p, Transform::identity(), None)
        }
    }
    pub fn round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, p: &Paint) {
        if w <= 0. || h <= 0. {
            return;
        }
        let r = r.min(w / 2.).min(h / 2.).max(0.);
        let d = r * 0.447715;
        let (a, b) = (x + w, y + h);
        let mut q = PathBuilder::new();
        q.move_to(x + r, y);
        q.line_to(a - r, y);
        q.cubic_to(a - d, y, a, y + d, a, y + r);
        q.line_to(a, b - r);
        q.cubic_to(a, b - d, a - d, b, a - r, b);
        q.line_to(x + r, b);
        q.cubic_to(x + d, b, x, b - d, x, b - r);
        q.line_to(x, y + r);
        q.cubic_to(x, y + d, x + d, y, x + r, y);
        q.close();
        if let Some(path) = q.finish() {
            self.fill(&path, p)
        }
    }
    pub fn circle(&mut self, x: f32, y: f32, r: f32, p: &Paint) {
        if let Some(path) = PathBuilder::from_circle(x, y, r) {
            self.fill(&path, p)
        }
    }
    pub fn restore(&mut self, base: &Self, r: IntRect) {
        if let Some(r) = self
            .bounds()
            .intersect(&base.bounds())
            .and_then(|b| b.intersect(&r))
        {
            for y in r.top()..r.bottom() {
                let row = |w: u32| {
                    let s = y as usize * w as usize + r.left() as usize;
                    s..s + r.width() as usize
                };
                let dest = row(self.0.width());
                self.0.pixels_mut()[dest].copy_from_slice(&base.0.pixels()[row(base.0.width())]);
            }
        }
    }
}

struct Mask {
    left: i64,
    top: i64,
    width: usize,
    alpha: Vec<u8>,
}
type MaskKey = (u16, u32, u32, u32);
pub struct Face(
    FontRef<'static>,
    std::cell::RefCell<std::collections::HashMap<MaskKey, Mask>>,
);
impl Face {
    pub fn embedded(bytes: &'static [u8]) -> Result<Self, ab_glyph::InvalidFont> {
        FontRef::try_from_slice(bytes).map(|font| Self(font, Default::default()))
    }
    pub fn center(&self, c: &mut Canvas, text: &str, x: f32, baseline: f32, size: f32, ink: Color) {
        let f = self.0.as_scaled(size);
        let mut pen = 0.;
        let mut prev = None;
        let mut glyphs = Vec::new();
        for ch in text.chars() {
            let id = f.glyph_id(ch);
            if let Some(last) = prev {
                pen += f.kern(last, id)
            }
            glyphs.push((id, pen));
            pen += f.h_advance(id);
            prev = Some(id);
        }
        let (w, h) = (c.0.width() as usize, c.0.height() as usize);
        for (id, dx) in glyphs {
            let pos = point(x - pen / 2. + dx, baseline);
            let key = (id.0, size.to_bits(), pos.x.to_bits(), pos.y.to_bits());
            let mut cache = self.1.borrow_mut();
            if cache.len() >= 64 && !cache.contains_key(&key) {
                cache.clear()
            }
            if let std::collections::hash_map::Entry::Vacant(slot) = cache.entry(key) {
                let Some(g) = self.0.outline_glyph(id.with_scale_and_position(size, pos)) else {
                    continue;
                };
                let b = g.px_bounds();
                let (width, height) = (b.width() as usize, b.height() as usize);
                if width == 0 || height == 0 || width.saturating_mul(height) > 131072 {
                    continue;
                }
                let mut alpha = vec![0; width * height];
                g.draw(|i, j, v| {
                    alpha[j as usize * width + i as usize] =
                        (v * 255.).round().clamp(0., 255.) as u8
                });
                slot.insert(Mask {
                    left: b.min.x as i64,
                    top: b.min.y as i64,
                    width,
                    alpha,
                });
            }
            let mask = &cache[&key];
            for (j, row) in mask.alpha.chunks(mask.width).enumerate() {
                let y = mask.top.wrapping_add(j as i64) as usize;
                if y >= h {
                    continue;
                }
                for (i, &coverage) in row.iter().enumerate() {
                    let x = mask.left.wrapping_add(i as i64) as usize;
                    if x >= w || coverage == 0 {
                        continue;
                    }
                    let dst = &mut c.0.pixels_mut()[y * w + x];
                    let a = (coverage as f32 * ink.alpha()).round() as u32;
                    let mix = |v: f32, d: u8| {
                        ((v * 255.).round() as u32 * a + d as u32 * (255 - a) + 127) / 255
                    };
                    *dst = PremultipliedColorU8::from_rgba(
                        mix(ink.red(), dst.red()) as u8,
                        mix(ink.green(), dst.green()) as u8,
                        mix(ink.blue(), dst.blue()) as u8,
                        mix(1., dst.alpha()) as u8,
                    )
                    .unwrap();
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub w: u32,
    pub h: u32,
    pub stride: u32,
    pub x: u32,
    pub y: u32,
    pub bytes: u32,
}
impl Layout {
    pub fn validate(self) -> io::Result<()> {
        let Self {
            w,
            h,
            stride,
            x,
            y,
            bytes,
        } = self;
        let end = (u64::from(x) + u64::from(w)) * 4;
        if w == 0
            || h == 0
            || end > stride.into()
            || u64::from(w) * u64::from(h) > 8_388_608
            || (u64::from(y) + u64::from(h)) > u64::from(bytes / stride)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid framebuffer geometry",
            ));
        }
        Ok(())
    }
    pub fn transfer(
        self,
        c: &Canvas,
        damage: &[IntRect],
        scratch: &mut Vec<u8>,
        mut write: impl FnMut(u64, &[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        self.validate()?;
        if (self.w, self.h) != (c.0.width(), c.0.height()) {
            return Err(io::Error::other("surface mismatch"));
        }
        for r in damage {
            let Some(r) = r.intersect(&c.bounds()) else {
                continue;
            };
            let n = r.width() as usize * 4;
            let rows = if n == self.stride as usize { 32 } else { 1 };
            for y in (r.top()..r.bottom()).step_by(rows) {
                let count = rows.min((r.bottom() - y) as usize);
                scratch.resize(n * count, 0);
                let start = (y as usize * self.w as usize + r.left() as usize) * 4;
                for (src, dst) in c.0.data()[start..start + n * count]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(scratch.as_chunks_mut::<4>().0.iter_mut())
                {
                    dst.copy_from_slice(&[src[2], src[1], src[0], 0]);
                }
                write(
                    (self.y + y as u32) as u64 * self.stride as u64
                        + (self.x + r.left() as u32) as u64 * 4,
                    scratch,
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_bad_geometry() {
        let l = Layout {
            w: 2,
            h: 2,
            x: 0,
            y: 0,
            stride: 8,
            bytes: 16,
        };
        for bad in [
            Layout { stride: 0, ..l },
            Layout { bytes: 15, ..l },
            Layout { x: u32::MAX, ..l },
            Layout {
                stride: u32::MAX,
                y: u32::MAX,
                ..l
            },
            Layout { w: 0, ..l },
        ] {
            assert!(bad.validate().is_err())
        }
    }
    #[test]
    fn padded_viewport() {
        let l = Layout {
            w: 2,
            h: 2,
            x: 1,
            y: 1,
            stride: 16,
            bytes: 48,
        };
        let mut c = Canvas::new(2, 2).unwrap();
        c.rect(-1., -1., 4., 4., &solid(0x123456, 255));
        let mut bytes = [99; 48];
        let damage = IntRect::from_xywh(-2, -1, 3, 4).unwrap();
        l.transfer(&c, &[damage], &mut vec![], |off, b| {
            bytes[off as usize..off as usize + b.len()].copy_from_slice(b);
            Ok(())
        })
        .unwrap();
        let mut expected = [99; 48];
        for i in [20, 36] {
            expected[i..i + 4].copy_from_slice(&[0x56, 0x34, 0x12, 0])
        }
        assert_eq!(bytes, expected)
    }
    #[test]
    fn batches_and_errors() {
        let l = Layout {
            w: 1,
            h: 33,
            x: 0,
            y: 0,
            stride: 4,
            bytes: 132,
        };
        let c = Canvas::new(1, 33).unwrap();
        let mut calls = vec![];
        l.transfer(&c, &[c.bounds()], &mut vec![], |o, b| {
            calls.push((o, b.len()));
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, [(0, 128), (128, 4)]);
        assert!(
            l.transfer(&c, &[c.bounds()], &mut vec![], |_, _| Err(
                io::Error::other("short")
            ))
            .is_err()
        )
    }
    #[test]
    fn blending() {
        let mut c = Canvas::new(8, 8).unwrap();
        c.rect(0., 0., 8., 8., &solid(0x0000ff, 255));
        c.rect(-5., -5., 6., 6., &solid(0xff0000, 128));
        assert_eq!(&c.0.data()[..8], &[128, 0, 127, 255, 0, 0, 255, 255]);
    }
}
