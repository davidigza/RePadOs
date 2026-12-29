#[cfg(target_os = "linux")]
fn main() {
    use repados_sandbox::{SandboxPlan, restrict_child};
    use repados_security::Capability;

    assert_eq!(unsafe { libc::geteuid() }, 0);
    assert_ne!(unsafe { libc::getpid() }, 1);

    let plan = SandboxPlan::new(
        "org.repados.system",
        "/usr/bin/repados-system",
        &[
            Capability::Display,
            Capability::Input,
            Capability::Telemetry,
        ],
    )
    .expect("Invalid sandbox plan");

    println!("RUST_SANDBOX_PLAN_OK");

    // Dedicated, single-threaded diagnostic process.
    // Any failure terminates this process.
    unsafe { restrict_child(&plan) }.expect("Sandbox activation failed");

    let (mut ruid, mut euid, mut suid) = (0, 0, 0);
    let (mut rgid, mut egid, mut sgid) = (0, 0, 0);

    assert_eq!(
        unsafe { libc::getresuid(&mut ruid, &mut euid, &mut suid) },
        0
    );

    assert_eq!(
        unsafe { libc::getresgid(&mut rgid, &mut egid, &mut sgid) },
        0
    );

    assert_eq!((ruid, euid, suid), (20001, 20001, 20001));

    assert_eq!((rgid, egid, sgid), (20001, 20001, 20001));

    println!("RUST_IDENTITY_OK");

    assert_eq!(unsafe { libc::getgroups(0, std::ptr::null_mut()) }, 0);

    println!("RUST_SUPPLEMENTARY_GROUPS_EMPTY");

    assert_eq!(
        unsafe { libc::prctl(libc::PR_GET_NO_NEW_PRIVS, 0usize, 0usize, 0usize, 0usize) },
        1
    );

    println!("RUST_NO_NEW_PRIVS_OK");

    let status =
        std::fs::read_to_string("/proc/self/status").expect("Cannot inspect process status");

    for key in ["CapInh:", "CapPrm:", "CapEff:", "CapAmb:"] {
        let line = status
            .lines()
            .find(|line| line.starts_with(key))
            .expect("Missing capability field");

        let value = line
            .split_whitespace()
            .nth(1)
            .expect("Missing capability value");

        assert_eq!(
            u64::from_str_radix(value, 16).unwrap(),
            0,
            "Unexpected capabilities: {key}"
        );

        println!("RUST_CAPABILITY_ZERO {key}");
    }

    assert_eq!(unsafe { libc::setuid(0) }, -1);

    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::EPERM)
    );

    assert_eq!(unsafe { libc::setgid(0) }, -1);

    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::EPERM)
    );

    println!("RUST_ROOT_RECOVERY_DENIED");

    assert_eq!(
        unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 0usize, 0usize, 0usize, 0usize) },
        -1
    );

    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::EINVAL)
    );

    println!("RUST_NO_NEW_PRIVS_IRREVERSIBLE");

    let limits = plan.limits();

    for (resource, expected, name) in [
        (libc::RLIMIT_AS, limits.address_space_bytes, "AS"),
        (libc::RLIMIT_NOFILE, limits.open_files, "NOFILE"),
        (libc::RLIMIT_NPROC, limits.processes, "NPROC"),
        (libc::RLIMIT_CPU, limits.cpu_seconds, "CPU"),
        (libc::RLIMIT_CORE, limits.core_dump_bytes, "CORE"),
    ] {
        let mut actual = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };

        assert_eq!(unsafe { libc::getrlimit(resource, &mut actual) }, 0);

        assert_eq!(actual.rlim_cur, expected);
        assert_eq!(actual.rlim_max, expected);

        println!("RUST_LIMIT_OK {name}={expected}");
    }

    let memory = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            4096,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        )
    };

    assert_ne!(memory, libc::MAP_FAILED);

    unsafe {
        memory.cast::<u8>().write_volatile(42);

        assert_eq!(memory.cast::<u8>().read_volatile(), 42);

        assert_eq!(libc::munmap(memory, 4096), 0);
    }

    println!("RUST_NORMAL_MEMORY_OK");

    let excessive = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            257 * 1024 * 1024,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        )
    };

    assert_eq!(excessive, libc::MAP_FAILED);

    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::ENOMEM)
    );

    println!("RUST_MEMORY_LIMIT_ENFORCED");

    let raised = libc::rlimit {
        rlim_cur: 512 * 1024 * 1024,
        rlim_max: 512 * 1024 * 1024,
    };

    assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_AS, &raised) }, -1);

    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::EPERM)
    );

    println!("RUST_HARD_LIMIT_ESCALATION_DENIED");
    println!("RUST_SANDBOX_KERNEL_PASS");
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This diagnostic requires Linux");
    std::process::exit(1);
}
