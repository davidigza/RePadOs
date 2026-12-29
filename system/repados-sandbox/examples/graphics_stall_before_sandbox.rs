#[cfg(target_os = "linux")]
fn stall() -> ! {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}

#[cfg(target_os = "linux")]
fn main() {
    eprintln!("FAULT_BEFORE_SANDBOX_READY");
    stall();
}

#[cfg(not(target_os = "linux"))]
fn main() {
    std::process::exit(1);
}
