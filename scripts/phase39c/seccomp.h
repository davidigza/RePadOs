#ifndef REPADOS_SECCOMP_H
#define REPADOS_SECCOMP_H

#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <sys/syscall.h>
#include <sys/socket.h>
#include <sys/prctl.h>
#include <stddef.h>
#include <stdint.h>
#include <errno.h>
#include <unistd.h>

#define SC_ALLOW(nr) \
    BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, nr, 0, 1), \
    BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW)

static int install_seccomp_probe(void) {
    struct sock_filter filter[] = {
        BPF_STMT(
            BPF_LD | BPF_W | BPF_ABS,
            offsetof(struct seccomp_data, arch)
        ),

        BPF_JUMP(
            BPF_JMP | BPF_JEQ | BPF_K,
            AUDIT_ARCH_AARCH64, 1, 0
        ),

        BPF_STMT(
            BPF_RET | BPF_K,
            SECCOMP_RET_KILL_PROCESS
        ),

        BPF_STMT(
            BPF_LD | BPF_W | BPF_ABS,
            offsetof(struct seccomp_data, nr)
        ),

        SC_ALLOW(__NR_read),
        SC_ALLOW(__NR_write),
        SC_ALLOW(__NR_close),
        SC_ALLOW(__NR_exit),
        SC_ALLOW(__NR_exit_group),
        SC_ALLOW(__NR_rt_sigreturn),
        SC_ALLOW(__NR_getuid),
        SC_ALLOW(__NR_geteuid),
        SC_ALLOW(__NR_getgid),
        SC_ALLOW(__NR_getegid),
        SC_ALLOW(__NR_clock_gettime),
        SC_ALLOW(__NR_mmap),
        SC_ALLOW(__NR_munmap),
        SC_ALLOW(__NR_brk),

        BPF_STMT(
            BPF_RET | BPF_K,
            SECCOMP_RET_ERRNO | EPERM
        )
    };

    struct sock_fprog program = {
        .len = (unsigned short)(
            sizeof(filter) / sizeof(filter[0])
        ),
        .filter = filter
    };

    if (prctl(
        PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0
    ) != 0) {
        return -1;
    }

    return prctl(
        PR_SET_SECCOMP,
        SECCOMP_MODE_FILTER,
        &program, 0, 0
    );
}

#define SC_LOG(message) \
    do { \
        static const char msg[] = message "\n"; \
        if (write(1, msg, sizeof(msg)-1) \
            != (ssize_t)(sizeof(msg)-1)) \
            _exit(92); \
    } while (0)

#define SC_DENIED(expression, message) \
    do { \
        errno = 0; \
        if ((expression) != -1 || errno != EPERM) \
            _exit(91); \
        SC_LOG(message); \
    } while (0)

static void seccomp_child(void) {
    VERIFY(setgroups(0, NULL) == 0);

    VERIFY(setresgid(
        SANDBOX_GID,
        SANDBOX_GID,
        SANDBOX_GID
    ) == 0);

    VERIFY(setresuid(
        SANDBOX_UID,
        SANDBOX_UID,
        SANDBOX_UID
    ) == 0);

    VERIFY(install_seccomp_probe() == 0);

    SC_LOG("SECCOMP_FILTER_INSTALLED");

    if (syscall(__NR_getuid) != SANDBOX_UID)
        _exit(93);

    if (syscall(__NR_getgid) != SANDBOX_GID)
        _exit(94);

    SC_LOG("SECCOMP_ALLOWED_IDENTITY_OK");

    struct timespec ts;

    if (syscall(
        __NR_clock_gettime,
        CLOCK_MONOTONIC,
        &ts
    ) != 0)
        _exit(95);

    SC_LOG("SECCOMP_ALLOWED_CLOCK_OK");

    void *memory = mmap(
        NULL, 4096,
        PROT_READ | PROT_WRITE,
        MAP_PRIVATE | MAP_ANONYMOUS,
        -1, 0
    );

    if (memory == MAP_FAILED)
        _exit(96);

    ((volatile unsigned char *)memory)[0] = 42;

    if (((volatile unsigned char *)memory)[0] != 42)
        _exit(97);

    if (munmap(memory, 4096) != 0)
        _exit(98);

    SC_LOG("SECCOMP_ALLOWED_MEMORY_OK");

    SC_DENIED(
        syscall(__NR_socket, AF_INET, SOCK_STREAM, 0),
        "SECCOMP_NETWORK_SOCKET_DENIED"
    );

    SC_DENIED(
        syscall(__NR_socket, AF_UNIX, SOCK_STREAM, 0),
        "SECCOMP_NEW_UNIX_SOCKET_DENIED"
    );

    SC_DENIED(
        syscall(__NR_openat, AT_FDCWD,
                "/dev/null", O_RDONLY, 0),
        "SECCOMP_OPENAT_DENIED"
    );

    SC_DENIED(
        syscall(__NR_ptrace, 0, 0, 0, 0),
        "SECCOMP_PTRACE_DENIED"
    );

    SC_DENIED(
        syscall(__NR_mount, NULL, NULL, NULL, 0, NULL),
        "SECCOMP_MOUNT_DENIED"
    );

    SC_DENIED(
        syscall(__NR_init_module, NULL, 0, NULL),
        "SECCOMP_MODULE_DENIED"
    );

    SC_DENIED(
        syscall(__NR_getpid),
        "SECCOMP_DEFAULT_DENY_OK"
    );

    SC_DENIED(
        syscall(__NR_prctl,
                PR_SET_NO_NEW_PRIVS, 0, 0, 0, 0),
        "SECCOMP_POLICY_CHANGE_DENIED"
    );

    SC_LOG("SECCOMP_CHILD_PASS");

    _exit(0);
}

static void seccomp_suite(void) {
    fflush(NULL);

    pid_t pid = fork();
    CHECK(pid >= 0);

    if (pid == 0)
        seccomp_child();

    int status;

    CHECK(waitpid(pid, &status, 0) == pid);
    CHECK(WIFEXITED(status));
    CHECK(WEXITSTATUS(status) == 0);

    CHECK(geteuid() == 0);
    CHECK(prctl(PR_GET_SECCOMP, 0, 0, 0, 0) == 0);

    puts("SECCOMP_SUPERVISOR_UNAFFECTED");
    puts("PHASE39C3C_SECCOMP_PASS");
}

#endif
