#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn run() -> std::io::Result<()> {
    use repados_sandbox::{SandboxPlan, install_graphics_filter, isolate_child};

    use repados_security::Capability;

    use repados_surface_linux::{SealedSurface, retina_layout};

    use std::os::fd::AsRawFd;

    let plan = SandboxPlan::new(
        "org.repados.system",
        "/usr/bin/repados-system",
        &[Capability::Display],
    )?;

    let layout = retina_layout();

    assert_eq!(layout.bytes(), 12_582_912);

    eprintln!("RUST_GRAPHICS_SURFACE_PLAN_OK");

    unsafe {
        isolate_child(&plan)?;
        install_graphics_filter()?;
    }

    assert_eq!(unsafe { libc::getuid() }, 20001);
    assert_eq!(unsafe { libc::getgid() }, 20001);

    eprintln!("RUST_GRAPHICS_SURFACE_SANDBOX_ACTIVE");

    let mut pixels = vec![0u8; layout.bytes()];

    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        pixel.copy_from_slice(&[(index % 251) as u8, ((index / 1536) % 251) as u8, 51, 255]);
    }

    eprintln!("RUST_GRAPHICS_PIXELS_READY");

    let surface = SealedSurface::create(layout, &pixels).map_err(|error| {
        eprintln!("RUST_GRAPHICS_CREATE_ERROR {:?}", error);
        error
    })?;

    eprintln!("RUST_GRAPHICS_SURFACE_CREATED");

    surface.verify()?;

    eprintln!("RUST_GRAPHICS_SURFACE_VERIFIED");

    let fd = surface.descriptor().as_raw_fd();

    let seals = unsafe { libc::fcntl(fd, libc::F_GET_SEALS) };

    assert!(seals >= 0);
    assert_eq!(seals & 0x002f, 0x002f);

    eprintln!("RUST_GRAPHICS_FIVE_SEALS_OK");

    let mapping = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            layout.bytes(),
            libc::PROT_READ,
            libc::MAP_SHARED,
            fd,
            0,
        )
    };

    if mapping == libc::MAP_FAILED {
        return Err(std::io::Error::last_os_error());
    }

    let equal = unsafe {
        let bytes = std::slice::from_raw_parts(mapping.cast::<u8>(), layout.bytes());

        bytes == pixels.as_slice()
    };

    assert_eq!(unsafe { libc::munmap(mapping, layout.bytes()) }, 0);

    assert!(equal);

    eprintln!("RUST_GRAPHICS_PIXEL_INTEGRITY_OK bytes={}", layout.bytes());

    drop(surface);
    drop(pixels);

    eprintln!("RUST_GRAPHICS_SURFACE_RELEASED");
    eprintln!("RUST_GRAPHICS_SURFACE_PROBE_PASS");

    Ok(())
}

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn main() {
    match run() {
        Ok(()) => unsafe {
            libc::_exit(0);
        },
        Err(error) => {
            eprintln!("GRAPHICS_SURFACE_ERROR {error:?}");

            unsafe {
                libc::_exit(125);
            }
        }
    }
}

#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
fn main() {
    eprintln!("Linux ARM64 diagnostic only");
    std::process::exit(1);
}
