#ifndef REPADOS_ADVERSARIAL_H
#define REPADOS_ADVERSARIAL_H

#define ADV_ROOT "/tmp/repados-adversarial"

static void adversarial_child(void) {
    VERIFY(geteuid() == 0);

    VERIFY(unshare(CLONE_NEWNS) == 0);

    VERIFY(mount(
        NULL, "/", NULL,
        MS_REC | MS_PRIVATE, NULL
    ) == 0);

    VERIFY(mount(
        "tmpfs", ADV_ROOT, "tmpfs",
        MS_NOSUID | MS_NODEV | MS_NOEXEC,
        "size=16m,mode=0755"
    ) == 0);

    VERIFY(mkdir(ADV_ROOT "/data", 0700) == 0);

    VERIFY(chown(
        ADV_ROOT "/data",
        SANDBOX_UID, SANDBOX_GID
    ) == 0);

    VERIFY(syscall(
        __NR_close_range, 3U, ~0U, 0U
    ) == 0);

    VERIFY(chdir(ADV_ROOT) == 0);
    VERIFY(chroot(".") == 0);
    VERIFY(chdir("/") == 0);

    res_identity();

    res_limit(RLIMIT_AS, RES_AS);
    res_limit(RLIMIT_NOFILE, RES_FILES);
    res_limit(RLIMIT_NPROC, RES_PROCESSES);
    res_limit(RLIMIT_CPU, RES_CPU);
    res_limit(RLIMIT_CORE, 0);

    puts("ADV_IDENTITY_FILESYSTEM_LIMITS_OK");

    fs_expect_missing("/dev/null");
    fs_expect_missing("/proc/self/status");
    fs_expect_missing("/sys/kernel");

    fs_expect_missing(
        "/../../tmp/repados-adversarial-secret"
    );

    puts("ADV_SYSTEM_PATHS_ISOLATED");

    fs_create_file(
        "/data/authorized.txt",
        "authorized application data"
    );

    int private_fd = open(
        "/data/authorized.txt",
        O_RDONLY | O_CLOEXEC
    );

    VERIFY(private_fd == 3);

    errno = 0;
    VERIFY(fcntl(4, F_GETFD) == -1);
    VERIFY(errno == EBADF);

    puts("ADV_DESCRIPTOR_ISOLATION_OK");

    VERIFY(install_seccomp_probe() == 0);

    SC_LOG("ADV_COMBINED_SANDBOX_ACTIVE");

    /*
     * Authorized functionality must remain
     * operational after all protections.
     */
    char buffer[32] = {0};

    if (read(private_fd, buffer, sizeof(buffer)) != 27)
        _exit(110);

    if (memcmp(
        buffer,
        "authorized application data",
        27
    ) != 0)
        _exit(111);

    if (close(private_fd) != 0)
        _exit(112);

    SC_LOG("ADV_AUTHORIZED_READ_OK");

    if (syscall(__NR_getuid) != SANDBOX_UID)
        _exit(113);

    if (syscall(__NR_getgid) != SANDBOX_GID)
        _exit(114);

    SC_LOG("ADV_IDENTITY_PRESERVED");

    void *memory = mmap(
        NULL, 4096,
        PROT_READ | PROT_WRITE,
        MAP_PRIVATE | MAP_ANONYMOUS,
        -1, 0
    );

    if (memory == MAP_FAILED)
        _exit(115);

    ((volatile unsigned char *)memory)[0] = 42;

    if (((volatile unsigned char *)memory)[0] != 42)
        _exit(116);

    if (munmap(memory, 4096) != 0)
        _exit(117);

    SC_LOG("ADV_AUTHORIZED_MEMORY_OK");

    /*
     * Resource exhaustion must remain blocked
     * even after seccomp activation.
     */
    errno = 0;

    memory = mmap(
        NULL, 257 * RES_MIB,
        PROT_READ | PROT_WRITE,
        MAP_PRIVATE | MAP_ANONYMOUS,
        -1, 0
    );

    if (memory != MAP_FAILED || errno != ENOMEM)
        _exit(118);

    SC_LOG("ADV_MEMORY_LIMIT_PRESERVED");

    SC_DENIED(
        syscall(__NR_setuid, 0),
        "ADV_ROOT_RECOVERY_DENIED"
    );

    SC_DENIED(
        syscall(__NR_socket, AF_INET, SOCK_STREAM, 0),
        "ADV_NETWORK_DENIED"
    );

    SC_DENIED(
        syscall(__NR_openat, AT_FDCWD,
                "/dev/null", O_RDONLY, 0),
        "ADV_DEVICE_ACCESS_DENIED"
    );

    SC_DENIED(
        syscall(__NR_openat, AT_FDCWD,
                "/proc/self/status", O_RDONLY, 0),
        "ADV_PROC_ACCESS_DENIED"
    );

    SC_DENIED(
        syscall(__NR_mount, NULL, NULL, NULL, 0, NULL),
        "ADV_MOUNT_DENIED"
    );

    SC_DENIED(
        syscall(__NR_unshare, CLONE_NEWNS),
        "ADV_NAMESPACE_CHANGE_DENIED"
    );

    SC_DENIED(
        syscall(__NR_chroot, "/"),
        "ADV_CHROOT_CHANGE_DENIED"
    );

    SC_DENIED(
        syscall(__NR_ptrace, 0, 0, 0, 0),
        "ADV_PTRACE_DENIED"
    );

    SC_DENIED(
        syscall(__NR_clone, SIGCHLD, 0, 0, 0, 0),
        "ADV_PROCESS_CREATION_DENIED"
    );

    SC_DENIED(
        syscall(__NR_execve, "/nonexistent", NULL, NULL),
        "ADV_EXECUTION_DENIED"
    );

    SC_DENIED(
        syscall(__NR_prctl,
                PR_SET_NO_NEW_PRIVS, 0, 0, 0, 0),
        "ADV_POLICY_CHANGE_DENIED"
    );

    SC_LOG("ADV_CHILD_PASS");

    _exit(0);
}

static void adversarial_suite(void) {
    CHECK(mkdir(ADV_ROOT, 0755) == 0);

    fs_create_file(
        "/tmp/repados-adversarial-secret",
        "supervisor test fixture"
    );

    fflush(NULL);

    pid_t pid = fork();

    CHECK(pid >= 0);

    if (pid == 0)
        adversarial_child();

    int status;

    CHECK(waitpid(pid, &status, 0) == pid);
    CHECK(WIFEXITED(status));
    CHECK(WEXITSTATUS(status) == 0);

    CHECK(geteuid() == 0);

    CHECK(prctl(
        PR_GET_SECCOMP, 0, 0, 0, 0
    ) == 0);

    CHECK(access("/dev/null", F_OK) == 0);
    CHECK(access("/proc/self/status", F_OK) == 0);

    CHECK(access(
        "/tmp/repados-adversarial-secret",
        F_OK
    ) == 0);

    CHECK(access(ADV_ROOT "/data", F_OK) == -1);
    CHECK(errno == ENOENT);

    CHECK(rmdir(ADV_ROOT) == 0);

    CHECK(unlink(
        "/tmp/repados-adversarial-secret"
    ) == 0);

    errno = 0;

    CHECK(waitpid(
        -1, &status, WNOHANG
    ) == -1 && errno == ECHILD);

    puts("ADV_SUPERVISOR_UNAFFECTED");
    puts("ADV_CLEANUP_OK");
    puts("PHASE39C6_ADVERSARIAL_PASS");
}

#endif
