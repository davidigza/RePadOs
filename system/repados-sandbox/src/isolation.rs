use crate::SandboxPlan;
use std::ffi::CString;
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

fn drop_bounding_capabilities() -> io::Result<()> {
    let last = std::fs::read_to_string("/proc/sys/kernel/cap_last_cap")?
        .trim()
        .parse::<u32>()
        .map_err(|_| io::ErrorKind::InvalidData)?;

    if last > 63 {
        return Err(io::ErrorKind::Unsupported.into());
    }

    for capability in 0..=last {
        checked(unsafe {
            libc::prctl(
                libc::PR_CAPBSET_DROP,
                capability as libc::c_ulong,
                0usize,
                0usize,
                0usize,
            )
        })?;
    }

    for capability in 0..=last {
        if unsafe {
            libc::prctl(
                libc::PR_CAPBSET_READ,
                capability as libc::c_ulong,
                0usize,
                0usize,
                0usize,
            )
        } != 0
        {
            return Err(denied());
        }
    }

    checked(unsafe {
        libc::prctl(
            libc::PR_CAP_AMBIENT,
            libc::PR_CAP_AMBIENT_CLEAR_ALL as libc::c_ulong,
            0usize,
            0usize,
            0usize,
        )
    })?;

    Ok(())
}

fn close_inherited_descriptors() -> io::Result<()> {
    let result = unsafe { libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0u32) };

    if result == -1 {
        return Err(io::Error::last_os_error());
    }

    Ok(())
}

fn private_filesystem(plan: &SandboxPlan) -> io::Result<()> {
    let root = CString::new("/tmp/repados-rust-sandbox").unwrap();

    let identity = plan.identity();

    unsafe {
        checked(libc::unshare(libc::CLONE_NEWNS))?;

        checked(libc::mount(
            std::ptr::null(),
            c"/".as_ptr(),
            std::ptr::null(),
            libc::MS_REC | libc::MS_PRIVATE,
            std::ptr::null(),
        ))?;

        checked(libc::mount(
            c"tmpfs".as_ptr(),
            root.as_ptr(),
            c"tmpfs".as_ptr(),
            libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC,
            c"size=16m,mode=0755".as_ptr().cast(),
        ))?;

        checked(libc::chdir(root.as_ptr()))?;

        for directory in [c"data", c"tmp"] {
            checked(libc::mkdir(directory.as_ptr(), 0o700))?;

            checked(libc::chown(
                directory.as_ptr(),
                identity.uid(),
                identity.gid(),
            ))?;
        }

        checked(libc::chroot(c".".as_ptr()))?;
        checked(libc::chdir(c"/".as_ptr()))?;
    }

    Ok(())
}

/// Irreversible diagnostic isolation.
///
/// # Safety
///
/// Only for a dedicated single-threaded Linux child.
/// The parent must create a trusted empty mountpoint.
/// On any error, terminate the child immediately.
/// This is not a complete production sandbox.
pub unsafe fn isolate_child(plan: &SandboxPlan) -> io::Result<()> {
    if unsafe { libc::getpid() } == 1 || unsafe { libc::geteuid() } != 0 {
        return Err(denied());
    }

    plan.limits().validate()?;

    drop_bounding_capabilities()?;
    close_inherited_descriptors()?;
    private_filesystem(plan)?;

    unsafe { crate::restrict_child(plan) }?;

    Ok(())
}
