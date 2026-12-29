#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn main() {
    use repados_sandbox::{SandboxPlan, install_runtime_filter, isolate_child};

    use repados_security::Capability;

    let plan = SandboxPlan::new(
        "org.repados.system",
        "/usr/bin/repados-system",
        &[Capability::Display],
    )
    .unwrap();

    unsafe { isolate_child(&plan) }.expect("Isolation failed");

    println!("RUST_SECCOMP_ISOLATION_OK");

    unsafe { install_runtime_filter() }.expect("Seccomp installation failed");

    println!("RUST_SECCOMP_FILTER_ACTIVE");

    assert_eq!(unsafe { libc::getuid() }, 20001);

    let mut memory = vec![0u8; 1024 * 1024];
    memory[0] = 42;

    assert_eq!(memory[0], 42);

    std::hint::black_box(&memory);

    println!("RUST_SECCOMP_ALLOCATOR_OK");

    let started = std::time::Instant::now();

    std::thread::sleep(std::time::Duration::from_millis(10));

    assert!(started.elapsed() >= std::time::Duration::from_millis(10));

    println!("RUST_SECCOMP_TIMERS_OK");

    fn denied(result: libc::c_long, name: &str) {
        assert_eq!(result, -1);

        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::EPERM)
        );

        println!("RUST_SECCOMP_DENIED {name}");
    }

    unsafe {
        denied(
            libc::syscall(libc::SYS_socket, libc::AF_INET, libc::SOCK_STREAM, 0),
            "NETWORK",
        );

        denied(
            libc::syscall(libc::SYS_socket, libc::AF_UNIX, libc::SOCK_STREAM, 0),
            "NEW_UNIX_SOCKET",
        );

        denied(
            libc::syscall(
                libc::SYS_openat,
                libc::AT_FDCWD,
                c"/dev/null".as_ptr(),
                libc::O_RDONLY,
                0,
            ),
            "DEVICE_ACCESS",
        );

        denied(libc::syscall(libc::SYS_setuid, 0), "ROOT_RECOVERY");

        denied(
            libc::syscall(libc::SYS_unshare, libc::CLONE_NEWNS),
            "NAMESPACE",
        );

        denied(libc::syscall(libc::SYS_ptrace, 0, 0, 0, 0), "PTRACE");

        denied(
            libc::syscall(libc::SYS_clone, libc::SIGCHLD, 0, 0, 0, 0),
            "PROCESS_CREATION",
        );

        denied(
            libc::syscall(libc::SYS_execve, c"/nonexistent".as_ptr(), 0usize, 0usize),
            "EXECUTION",
        );

        denied(
            libc::syscall(libc::SYS_prctl, libc::PR_SET_NO_NEW_PRIVS, 0, 0, 0, 0),
            "POLICY_CHANGE",
        );
    }

    drop(memory);

    println!("RUST_SECCOMP_PASS");
}

#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
fn main() {
    eprintln!("Linux ARM64 diagnostic only");
    std::process::exit(1);
}
