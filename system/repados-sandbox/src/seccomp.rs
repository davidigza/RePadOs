use std::io;

const AUDIT_ARCH_AARCH64: u32 = 0xc00000b7;

const LOAD_WORD: u16 = 0x20;
const JUMP_EQUAL: u16 = 0x15;
const RETURN: u16 = 0x06;

const ALLOW: u32 = 0x7fff0000;
const KILL_PROCESS: u32 = 0x80000000;
const ERRNO: u32 = 0x00050000;

fn instruction(code: u16, jt: u8, jf: u8, k: u32) -> libc::sock_filter {
    libc::sock_filter { code, jt, jf, k }
}

fn allowed_syscalls() -> Vec<libc::c_long> {
    vec![
        libc::SYS_read,
        libc::SYS_write,
        libc::SYS_readv,
        libc::SYS_writev,
        libc::SYS_close,
        libc::SYS_exit,
        libc::SYS_exit_group,
        libc::SYS_brk,
        libc::SYS_mmap,
        libc::SYS_munmap,
        libc::SYS_madvise,
        libc::SYS_futex,
        libc::SYS_clock_gettime,
        libc::SYS_clock_nanosleep,
        libc::SYS_getpid,
        libc::SYS_gettid,
        libc::SYS_getuid,
        libc::SYS_geteuid,
        libc::SYS_getgid,
        libc::SYS_getegid,
        libc::SYS_rt_sigaction,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigreturn,
        libc::SYS_sigaltstack,
        libc::SYS_sched_yield,
        libc::SYS_getrandom,
    ]
}

/// Installs an irreversible experimental runtime filter.
///
/// # Safety
///
/// Only call in a dedicated single-threaded application
/// process after identity and filesystem isolation.
/// On failure, terminate the process immediately.
pub unsafe fn install_runtime_filter() -> io::Result<()> {
    if unsafe { libc::getpid() } == 1 || unsafe { libc::geteuid() } == 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }

    if unsafe { libc::prctl(libc::PR_GET_NO_NEW_PRIVS, 0usize, 0usize, 0usize, 0usize) } != 1 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }

    let mut filter = vec![
        instruction(LOAD_WORD, 0, 0, 4),
        instruction(JUMP_EQUAL, 1, 0, AUDIT_ARCH_AARCH64),
        instruction(RETURN, 0, 0, KILL_PROCESS),
        instruction(LOAD_WORD, 0, 0, 0),
    ];

    for syscall in allowed_syscalls() {
        filter.push(instruction(JUMP_EQUAL, 0, 1, syscall as u32));

        filter.push(instruction(RETURN, 0, 0, ALLOW));
    }

    filter.push(instruction(RETURN, 0, 0, ERRNO | libc::EPERM as u32));

    let program = libc::sock_fprog {
        len: filter.len() as u16,
        filter: filter.as_mut_ptr(),
    };

    let result = unsafe {
        libc::prctl(
            libc::PR_SET_SECCOMP,
            libc::SECCOMP_MODE_FILTER as libc::c_ulong,
            &program as *const libc::sock_fprog,
            0usize,
            0usize,
        )
    };

    if result == -1 {
        return Err(io::Error::last_os_error());
    }

    Ok(())
}

// Experimental graphics producer profile.
// The original runtime profile remains unchanged.

const JUMP_GREATER: u16 = 0x25;
const JUMP_BITS_SET: u16 = 0x45;

const DENY: u32 = ERRNO | libc::EPERM as u32;

const GRAPHICS_FD: u32 = 1;

const MAX_SURFACE_BYTES: u32 = 12 * 1024 * 1024;

const MEMFD_FLAGS: u32 = 0x000b;

const SURFACE_SEALS: u32 = 0x002f;

fn argument_low(index: u32) -> u32 {
    16 + index * 8
}

fn argument_high(index: u32) -> u32 {
    argument_low(index) + 4
}

fn require_equal(block: &mut Vec<libc::sock_filter>, offset: u32, expected: u32) {
    block.push(instruction(LOAD_WORD, 0, 0, offset));

    block.push(instruction(JUMP_EQUAL, 1, 0, expected));

    block.push(instruction(RETURN, 0, 0, DENY));
}

fn require_u32(block: &mut Vec<libc::sock_filter>, argument: u32) {
    require_equal(block, argument_high(argument), 0);
}

fn require_argument(block: &mut Vec<libc::sock_filter>, argument: u32, expected: u32) {
    require_u32(block, argument);

    require_equal(block, argument_low(argument), expected);
}

fn append_rule(
    filter: &mut Vec<libc::sock_filter>,
    syscall: libc::c_long,
    mut block: Vec<libc::sock_filter>,
) {
    block.push(instruction(RETURN, 0, 0, ALLOW));

    let skip = u8::try_from(block.len()).expect("BPF rule exceeds jump range");

    filter.push(instruction(JUMP_EQUAL, 0, skip, syscall as u32));

    filter.extend(block);
}

fn graphics_filter() -> Vec<libc::sock_filter> {
    let mut filter = vec![
        instruction(LOAD_WORD, 0, 0, 4),
        instruction(JUMP_EQUAL, 1, 0, AUDIT_ARCH_AARCH64),
        instruction(RETURN, 0, 0, KILL_PROCESS),
        instruction(LOAD_WORD, 0, 0, 0),
    ];

    // Preserve the existing runtime allowlist,
    // except mmap, which needs argument checks.
    for syscall in allowed_syscalls() {
        if syscall == libc::SYS_mmap || syscall == libc::SYS_close {
            continue;
        }

        append_rule(&mut filter, syscall, Vec::new());
    }

    // Protect the dedicated graphics descriptor.
    // Linux consumes the low 32 bits of an fd argument.
    let block = vec![
        instruction(LOAD_WORD, 0, 0, argument_low(0)),
        instruction(JUMP_EQUAL, 0, 1, GRAPHICS_FD),
        instruction(RETURN, 0, 0, DENY),
    ];

    append_rule(&mut filter, libc::SYS_close, block);

    // mmap: prohibit executable mappings.
    let mut block = Vec::new();

    require_u32(&mut block, 2);

    block.push(instruction(LOAD_WORD, 0, 0, argument_low(2)));

    block.push(instruction(JUMP_BITS_SET, 0, 1, libc::PROT_EXEC as u32));

    block.push(instruction(RETURN, 0, 0, DENY));

    append_rule(&mut filter, libc::SYS_mmap, block);

    // memfd_create: require CLOEXEC, ALLOW_SEALING
    // and NOEXEC_SEAL.
    let mut block = Vec::new();

    require_argument(&mut block, 1, MEMFD_FLAGS);

    append_rule(&mut filter, libc::SYS_memfd_create, block);

    // ftruncate: positive lengths up to 12 MiB.
    let mut block = Vec::new();

    require_u32(&mut block, 1);

    block.push(instruction(LOAD_WORD, 0, 0, argument_low(1)));

    block.push(instruction(JUMP_EQUAL, 0, 1, 0));

    block.push(instruction(RETURN, 0, 0, DENY));

    block.push(instruction(JUMP_GREATER, 0, 1, MAX_SURFACE_BYTES));

    block.push(instruction(RETURN, 0, 0, DENY));

    append_rule(&mut filter, libc::SYS_ftruncate, block);

    // fcntl: allow only descriptor and seal queries,
    // or addition of the complete required seal set.
    let mut block = Vec::new();

    require_u32(&mut block, 1);

    block.push(instruction(LOAD_WORD, 0, 0, argument_low(1)));

    for command in [libc::F_GETFD, libc::F_GET_SEALS] {
        block.push(instruction(JUMP_EQUAL, 0, 1, command as u32));

        block.push(instruction(RETURN, 0, 0, ALLOW));
    }

    require_equal(&mut block, argument_low(1), libc::F_ADD_SEALS as u32);

    require_argument(&mut block, 2, SURFACE_SEALS);

    append_rule(&mut filter, libc::SYS_fcntl, block);

    // sendmsg: only the dedicated graphics endpoint.
    let mut block = Vec::new();

    require_argument(&mut block, 0, GRAPHICS_FD);

    require_argument(
        &mut block,
        2,
        (libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT) as u32,
    );

    append_rule(&mut filter, libc::SYS_sendmsg, block);

    // Metadata lookup for an existing descriptor.
    append_rule(&mut filter, libc::SYS_fstat, Vec::new());

    // Everything else is denied.
    filter.push(instruction(RETURN, 0, 0, DENY));

    filter
}

/// Installs the experimental graphics producer filter.
///
/// # Safety
///
/// Only call in a dedicated single-threaded application
/// after identity and filesystem isolation.
///
/// Descriptor 1 must be a trusted, connected graphics
/// socket supplied by the supervisor.
///
/// The caller must terminate immediately on failure.
pub unsafe fn install_graphics_filter() -> io::Result<()> {
    if unsafe { libc::getpid() } == 1 || unsafe { libc::geteuid() } == 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }

    if unsafe { libc::prctl(libc::PR_GET_NO_NEW_PRIVS, 0usize, 0usize, 0usize, 0usize) } != 1 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }

    // Bound the size of every regular file,
    // including memfd surfaces, independently of write.
    let mut previous: libc::rlimit = unsafe { std::mem::zeroed() };

    if unsafe { libc::getrlimit(libc::RLIMIT_FSIZE, &mut previous) } != 0 {
        return Err(io::Error::last_os_error());
    }

    let maximum = MAX_SURFACE_BYTES as libc::rlim_t;

    // Never increase an existing resource limit.
    let hard = previous.rlim_max.min(maximum);

    let limit = libc::rlimit {
        rlim_cur: previous.rlim_cur.min(hard),
        rlim_max: hard,
    };

    if unsafe { libc::setrlimit(libc::RLIMIT_FSIZE, &limit) } != 0 {
        return Err(io::Error::last_os_error());
    }

    let mut filter = graphics_filter();

    let program = libc::sock_fprog {
        len: u16::try_from(filter.len()).map_err(|_| io::ErrorKind::InvalidData)?,
        filter: filter.as_mut_ptr(),
    };

    let result = unsafe {
        libc::prctl(
            libc::PR_SET_SECCOMP,
            libc::SECCOMP_MODE_FILTER as libc::c_ulong,
            &program as *const libc::sock_fprog,
            0usize,
            0usize,
        )
    };

    if result == -1 {
        return Err(io::Error::last_os_error());
    }

    Ok(())
}
