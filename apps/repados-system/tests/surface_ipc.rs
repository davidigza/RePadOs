#![cfg(unix)]

use repados_compositor::{Compositor, Rect, SurfaceId, pixels::load_focused_surface};

use repados_protocol::AppId;
use repados_surface::SurfaceLayout;

use std::{
    fs::{self, File, OpenOptions},
    io,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

fn temporary_surface() -> File {
    let path = std::env::temp_dir().join(format!(
        "repados-surface-{}-{}",
        std::process::id(),
        NEXT_FILE.fetch_add(1, Ordering::Relaxed),
    ));

    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();

    // Remove the pathname while retaining the descriptor.
    fs::remove_file(path).unwrap();

    file
}

fn render(file: &File, width: u32, height: u32) -> bool {
    let mut child = Command::new(env!("CARGO_BIN_EXE_repados-system"))
        .arg("--surface-probe")
        .arg(width.to_string())
        .arg(height.to_string())
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::from(file.try_clone().unwrap()))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(5);

    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(10));
            }
            result => {
                let _ = child.kill();
                let _ = child.wait();

                panic!("application failed or timed out: {result:?}");
            }
        }
    }
}

fn compositor(width: u32, height: u32) -> (Compositor, SurfaceId) {
    let mut c = Compositor::new(width, height).unwrap();

    let id = c
        .create_surface(
            AppId::parse("org.repados.system").unwrap(),
            Rect::new(0, 0, width, height).unwrap(),
        )
        .unwrap();

    (c, id)
}

#[test]
fn independent_process_pixel_transfer() {
    let file = temporary_surface();

    assert!(render(&file, 2, 2));

    let (mut c, id) = compositor(2, 2);

    c.activate(id).unwrap();

    let pixels = load_focused_surface(&c, id, &file).unwrap();

    assert_eq!(
        pixels,
        [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ]
    );
}

#[test]
fn full_retina_surface_transfer() {
    let file = temporary_surface();

    assert!(render(&file, 1536, 2048));

    let (mut c, id) = compositor(1536, 2048);

    c.activate(id).unwrap();

    let pixels = load_focused_surface(&c, id, &file).unwrap();

    assert_eq!(
        pixels.len(),
        SurfaceLayout::new(1536, 2048).unwrap().bytes(),
    );

    assert_eq!(&pixels[..4], &[255, 0, 0, 255]);
    assert_eq!(&pixels[pixels.len() - 4..], &[255, 255, 255, 255],);
}

#[test]
fn unfocused_surface_is_rejected() {
    let file = temporary_surface();

    assert!(render(&file, 2, 2));

    let (c, id) = compositor(2, 2);

    let result = load_focused_surface(&c, id, &file);

    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied,);
}

#[test]
fn incorrect_surface_size_is_rejected() {
    let file = temporary_surface();

    assert!(render(&file, 2, 2));

    let (mut c, id) = compositor(4, 4);

    c.activate(id).unwrap();

    assert!(load_focused_surface(&c, id, &file).is_err());
}

#[test]
fn excessive_surface_allocation_is_rejected() {
    let file = temporary_surface();

    assert!(!render(&file, 4096, 4096));

    assert_eq!(file.metadata().unwrap().len(), 0);
}
