// Disposable profile in the user's private runtime directory. No persistent login.
use std::{
    env, fs, io,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::PathBuf,
    process::{Command, ExitCode},
    thread,
    time::Duration,
};

fn run() -> io::Result<()> {
    let runtime = PathBuf::from(
        env::var_os("XDG_RUNTIME_DIR").ok_or_else(|| io::Error::other("missing runtime"))?,
    );
    let meta = fs::symlink_metadata(&runtime)?;
    if !runtime.is_absolute()
        || !meta.is_dir()
        || meta.mode() & 0o077 != 0
        || meta.uid() == 0
        || meta.uid() != fs::metadata("/proc/self")?.uid()
        || env::var_os("WAYLAND_DISPLAY").is_none()
    {
        return Err(io::Error::other(
            "private non-root Wayland session required",
        ));
    }
    let home = "/mnt/rmc/home.html";
    if !fs::metadata(home)?.is_file() {
        return Err(io::Error::other("missing home"));
    }
    for attempt in 0..3 {
        let profile = runtime.join(format!("repados-cinema-{}-{attempt}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&profile)?;
        let result = Command::new("/usr/bin/google-chrome-stable")
            .arg(format!("--user-data-dir={}", profile.display()))
            .args([
                "--ozone-platform=wayland",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-sync",
                "--disable-background-networking",
                "--start-maximized",
            ])
            .arg(format!("--app=file://{home}"))
            .status();
        fs::remove_dir_all(&profile)?;
        if result?.success() {
            return Ok(());
        }
        eprintln!(
            "RePadOS: browser stopped unexpectedly, attempt {}",
            attempt + 1
        );
        if attempt < 2 {
            thread::sleep(Duration::from_secs(1 << attempt))
        }
    }
    Err(io::Error::other("restart limit reached"))
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
