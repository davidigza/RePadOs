// Linux UAPI linux/fb.h. The kernel copies the entire record, including reserved fields.
use super::*;
use std::{
    fs::{File, OpenOptions},
    os::{fd::AsRawFd, unix::fs::FileExt},
};
#[repr(C)]
#[derive(Default)]
struct Fix {
    id: [u8; 16],
    mem: libc::c_ulong,
    len: u32,
    kind: u32,
    aux: u32,
    visual: u32,
    steps: [u16; 3],
    stride: u32,
    mmio: libc::c_ulong,
    mmio_len: u32,
    accel: u32,
    caps: u16,
    reserved: [u16; 2],
}
#[repr(C)]
#[derive(Default)]
struct Var {
    w: u32,
    h: u32,
    vw: u32,
    vh: u32,
    x: u32,
    y: u32,
    bpp: u32,
    gray: u32,
    r: [u32; 3],
    g: [u32; 3],
    b: [u32; 3],
    a: [u32; 3],
    nonstd: u32,
    rest: [u32; 19],
}
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<Fix>() == 80);
    assert!(size_of::<Var>() == 160);
};
pub struct Framebuffer {
    file: File,
    layout: Layout,
    scratch: Vec<u8>,
}
impl Framebuffer {
    pub fn open() -> io::Result<Self> {
        let file = OpenOptions::new().write(true).open("/dev/fb0")?;
        let mut v = Var::default();
        let mut f = Fix::default();
        // SAFETY: fd stays open and each ioctl receives its own writable ABI record.
        unsafe {
            if libc::ioctl(file.as_raw_fd(), 0x4600, &mut v) < 0
                || libc::ioctl(file.as_raw_fd(), 0x4602, &mut f) < 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        if cfg!(target_endian = "big")
            || f.kind != 0
            || f.visual != 2
            || v.nonstd != 0
            || v.gray != 0
            || v.bpp != 32
            || v.r != [16, 8, 0]
            || v.g != [8, 8, 0]
            || v.b != [0, 8, 0]
            || v.a[1] != 0
            || v.w > v.vw
            || v.h > v.vh
            || v.x > v.vw - v.w
            || v.y > v.vh - v.h
        {
            return Err(io::Error::other(
                "expected little-endian packed XRGB8888 truecolor with valid viewport",
            ));
        }
        let layout = Layout {
            w: v.w,
            h: v.h,
            stride: f.stride,
            x: v.x,
            y: v.y,
            bytes: f.len,
        };
        layout.validate()?;
        eprintln!("fb0 XRGB8888 {layout:?}");
        Ok(Self {
            file,
            layout,
            scratch: Vec::new(),
        })
    }
}
impl Display for Framebuffer {
    fn size(&self) -> (u32, u32) {
        (self.layout.w, self.layout.h)
    }
    fn present(&mut self, c: &Canvas, r: &[IntRect]) -> io::Result<()> {
        self.layout.transfer(c, r, &mut self.scratch, |offset, b| {
            self.file.write_all_at(b, offset)
        })
    }
}
