#[cfg(target_os = "linux")]
fn main() {
    eprintln!("FAULT_PREMATURE_EXIT_READY");
    std::process::exit(42);
}

#[cfg(not(target_os = "linux"))]
fn main() {
    std::process::exit(1);
}
