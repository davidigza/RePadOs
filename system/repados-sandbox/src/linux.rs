use crate::SandboxPlan;
use std::io;

fn checked(result: libc::c_int) -> io::Result<()> {
    if result == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn denied() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

fn set_limit(resource: libc::c_int, value: u64) -> io::Result<()> {
    let limit = libc::rlimit {
        rlim_cur: value as libc::rlim_t,
        rlim_max: value as libc::rlim_t,
    };

    // SAFETY: limit points to an initialized rlimit.
    checked(unsafe { libc::setrlimit(resource as _, &limit) })
}

fn apply_limits(plan: &SandboxPlan) -> io::Result<()> {
    let limits = plan.limits();

    limits.validate()?;

    set_limit(libc::RLIMIT_CORE as libc::c_int, 0)?;
    set_limit(libc::RLIMIT_AS as libc::c_int, limits.address_space_bytes)?;
    set_limit(libc::RLIMIT_NOFILE as libc::c_int, limits.open_files)?;
    set_limit(libc::RLIMIT_NPROC as libc::c_int, limits.processes)?;
    set_limit(libc::RLIMIT_CPU as libc::c_int, limits.cpu_seconds)?;

    Ok(())
}

fn apply_identity(plan: &SandboxPlan) -> io::Result<()> {
    let identity = plan.identity();
    let uid = identity.uid();
    let gid = identity.gid();

    // SAFETY: identity operations affect the current process.
    unsafe {
        checked(libc::setgroups(0, std::ptr::null()))?;
        checked(libc::setresgid(gid, gid, gid))?;
        checked(libc::setresuid(uid, uid, uid))?;

        let (mut ruid, mut euid, mut suid) = (0, 0, 0);
        let (mut rgid, mut egid, mut sgid) = (0, 0, 0);

        checked(libc::getresuid(&mut ruid, &mut euid, &mut suid))?;

        checked(libc::getresgid(&mut rgid, &mut egid, &mut sgid))?;

        if (ruid, euid, suid) != (uid, uid, uid)
            || (rgid, egid, sgid) != (gid, gid, gid)
            || libc::getgroups(0, std::ptr::null_mut()) != 0
        {
            return Err(denied());
        }
    }

    Ok(())
}

fn no_new_privileges() -> io::Result<()> {
    // SAFETY: valid prctl operation with integer arguments.
    unsafe {
        checked(libc::prctl(
            libc::PR_SET_NO_NEW_PRIVS,
            1 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        ))?;

        if libc::prctl(
            libc::PR_GET_NO_NEW_PRIVS,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        ) != 1
        {
            return Err(denied());
        }
    }

    Ok(())
}

pub(super) fn restrict_child(plan: &SandboxPlan) -> io::Result<()> {
    // Refuse to modify PID 1 or a non-root process.
    if unsafe { libc::getpid() } == 1 || unsafe { libc::geteuid() } != 0 {
        return Err(denied());
    }

    plan.limits().validate()?;

    no_new_privileges()?;
    apply_limits(plan)?;
    apply_identity(plan)?;

    Ok(())
}
