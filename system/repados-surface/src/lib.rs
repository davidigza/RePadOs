#![forbid(unsafe_code)]

use std::io::{self, Write};

pub const BYTES_PER_PIXEL: usize = 4;
pub const MAX_DIMENSION: u32 = 4096;
pub const MAX_SURFACE_BYTES: usize = 12 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceLayout {
    width: u32,
    height: u32,
    stride: usize,
    bytes: usize,
}

impl SurfaceLayout {
    pub fn new(width: u32, height: u32) -> io::Result<Self> {
        if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
            return Err(invalid("invalid surface dimensions"));
        }

        let stride = width as usize * BYTES_PER_PIXEL;

        let bytes = stride
            .checked_mul(height as usize)
            .ok_or_else(|| invalid("surface size overflow"))?;

        if bytes > MAX_SURFACE_BYTES {
            return Err(invalid("surface exceeds memory budget"));
        }

        Ok(Self {
            width,
            height,
            stride,
            bytes,
        })
    }

    pub fn width(self) -> u32 {
        self.width
    }

    pub fn height(self) -> u32 {
        self.height
    }

    pub fn stride(self) -> usize {
        self.stride
    }

    pub fn bytes(self) -> usize {
        self.bytes
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub fn validate_pixels(layout: SurfaceLayout, pixels: &[u8]) -> io::Result<()> {
    if pixels.len() != layout.bytes() {
        return Err(invalid("incorrect pixel buffer size"));
    }

    // Initial format: opaque RGBA8888.
    if pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 255) {
        return Err(invalid("non-opaque pixel"));
    }

    Ok(())
}

#[cfg(unix)]
pub fn read_surface(file: &std::fs::File, layout: SurfaceLayout) -> io::Result<Vec<u8>> {
    use std::os::unix::fs::FileExt;

    if file.metadata()?.len() != layout.bytes() as u64 {
        return Err(invalid("incorrect surface file size"));
    }

    let mut pixels = vec![0u8; layout.bytes()];

    file.read_exact_at(&mut pixels, 0)?;

    validate_pixels(layout, &pixels)?;

    Ok(pixels)
}

pub fn write_test_pattern(writer: &mut impl Write, layout: SurfaceLayout) -> io::Result<()> {
    let mut row = vec![0u8; layout.stride()];

    for y in 0..layout.height() {
        for x in 0..layout.width() {
            let rgba = match (x < layout.width() / 2, y < layout.height() / 2) {
                (true, true) => [255, 0, 0, 255],
                (false, true) => [0, 255, 0, 255],
                (true, false) => [0, 0, 255, 255],
                (false, false) => [255, 255, 255, 255],
            };

            let offset = x as usize * 4;

            row[offset..offset + 4].copy_from_slice(&rgba);
        }

        writer.write_all(&row)?;
    }

    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retina_layout() {
        let layout = SurfaceLayout::new(1536, 2048).unwrap();

        assert_eq!(layout.stride(), 6144);
        assert_eq!(layout.bytes(), 12_582_912);
    }

    #[test]
    fn rejects_invalid_dimensions() {
        for (w, h) in [
            (0, 100),
            (100, 0),
            (4097, 100),
            (4096, 4096),
            (u32::MAX, u32::MAX),
        ] {
            assert!(SurfaceLayout::new(w, h).is_err());
        }
    }

    #[test]
    fn exact_rgba_pattern() {
        let layout = SurfaceLayout::new(2, 2).unwrap();

        let mut pixels = Vec::new();

        write_test_pattern(&mut pixels, layout).unwrap();

        assert_eq!(
            pixels,
            [
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ]
        );

        validate_pixels(layout, &pixels).unwrap();
    }

    #[test]
    fn rejects_invalid_pixel_buffers() {
        let layout = SurfaceLayout::new(1, 1).unwrap();

        assert!(validate_pixels(layout, &[0; 3]).is_err());
        assert!(validate_pixels(layout, &[0; 5]).is_err());
        assert!(validate_pixels(layout, &[0; 4]).is_err());
    }
}
