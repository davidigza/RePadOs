#ifndef REPADOS_RESOURCES_H
#define REPADOS_RESOURCES_H

#include <sys/resource.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <signal.h>
#include <stdint.h>
#include <errno.h>
#include <fcntl.h>
#include <unistd.h>

#define RES_MIB (1024UL * 1024UL)
#define RES_AS (256UL * RES_MIB)
#define RES_FILES 32
#define RES_PROCESSES 8
#define RES_CPU 120

static void res_limit(
    int resource,
    rlim_t value
) {
    struct rlimit limit = {
        .rlim_cur = value,
        .rlim_max = value
    };

    struct rlimit actual;

    VERIFY(setrlimit(resource, &limit) == 0);
    VERIFY(getrlimit(resource, &actual) == 0);
    VERIFY(actual.rlim_cur == value);
    VERIFY(actual.rlim_max == value);
}

static void res_identity(void) {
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

    VERIFY(prctl(
        PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0
    ) == 0);
}

static void resources_child(void) {
    VERIFY(syscall(
        __NR_close_range, 3U, ~0U, 0U
    ) == 0);

    res_identity();

    res_limit(RLIMIT_AS, RES_AS);
    res_limit(RLIMIT_NOFILE, RES_FILES);
    res_limit(RLIMIT_NPROC, RES_PROCESSES);
    res_limit(RLIMIT_CPU, RES_CPU);
    res_limit(RLIMIT_CORE, 0);

    puts("RES_ALL_LIMITS_INSTALLED");

    /*
     * A normal allocation must succeed.
     */
    void *memory = mmap(
        NULL,
        16 * RES_MIB,
        PROT_READ | PROT_WRITE,
        MAP_PRIVATE | MAP_ANONYMOUS,
        -1, 0
    );

    VERIFY(memory != MAP_FAILED);

    ((volatile unsigned char *)memory)[0] = 42;

    VERIFY(munmap(
        memory, 16 * RES_MIB
    ) == 0);

    puts("RES_NORMAL_MEMORY_OK");

    /*
     * A mapping exceeding the address-space
     * limit must be rejected.
     */
    errno = 0;

    memory = mmap(
        NULL,
        257 * RES_MIB,
        PROT_READ | PROT_WRITE,
        MAP_PRIVATE | MAP_ANONYMOUS,
        -1, 0
    );

    VERIFY(memory == MAP_FAILED);
    VERIFY(errno == ENOMEM);

    puts("RES_MEMORY_LIMIT_ENFORCED");

    /*
     * Exhaust the descriptor budget using
     * duplicates of the controlled console.
     */
    int descriptors[RES_FILES];
    size_t count = 0;

    while (count < RES_FILES) {
        int fd = dup(1);

        if (fd < 0)
            break;

        descriptors[count++] = fd;
    }

    VERIFY(count == RES_FILES - 3);
    VERIFY(errno == EMFILE);

    printf(
        "RES_DESCRIPTOR_LIMIT_ENFORCED "
        "additional=%zu limit=%d\n",
        count, RES_FILES
    );

    for (size_t i = 0; i < count; i++)
        VERIFY(close(descriptors[i]) == 0);

    int recovered = dup(1);

    VERIFY(recovered >= 0);
    VERIFY(close(recovered) == 0);

    puts("RES_DESCRIPTOR_RECOVERY_OK");

    /*
     * Verify the UID-wide process limit.
     * Children remain blocked on a pipe.
     */
    int gate[2];

    VERIFY(pipe2(gate, O_CLOEXEC) == 0);

    pid_t children[RES_PROCESSES];
    size_t spawned = 0;
    int denied = 0;

    while (spawned < RES_PROCESSES) {
        pid_t pid = fork();

        if (pid < 0) {
            denied = errno == EAGAIN;
            break;
        }

        if (pid == 0) {
            close(gate[1]);

            char byte;
            ssize_t result = read(
                gate[0], &byte, 1
            );

            close(gate[0]);

            _exit(result == 0 ? 0 : 1);
        }

        children[spawned++] = pid;
    }

    VERIFY(close(gate[0]) == 0);
    VERIFY(close(gate[1]) == 0);

    for (size_t i = 0; i < spawned; i++) {
        int status;

        VERIFY(waitpid(
            children[i], &status, 0
        ) == children[i]);

        VERIFY(WIFEXITED(status));
        VERIFY(WEXITSTATUS(status) == 0);
    }

    VERIFY(denied);
    VERIFY(spawned == RES_PROCESSES - 1);

    printf(
        "RES_PROCESS_LIMIT_ENFORCED "
        "children=%zu limit=%d\n",
        spawned, RES_PROCESSES
    );

    puts("RES_CHILDREN_REAPED");

    /*
     * Hard limits cannot be increased
     * by the unprivileged application.
     */
    struct rlimit raised = {
        .rlim_cur = 512 * RES_MIB,
        .rlim_max = 512 * RES_MIB
    };

    errno = 0;

    VERIFY(setrlimit(
        RLIMIT_AS, &raised
    ) == -1 && errno == EPERM);

    raised.rlim_cur = 64;
    raised.rlim_max = 64;

    errno = 0;

    VERIFY(setrlimit(
        RLIMIT_NOFILE, &raised
    ) == -1 && errno == EPERM);

    errno = 0;

    VERIFY(setrlimit(
        RLIMIT_NPROC, &raised
    ) == -1 && errno == EPERM);

    raised.rlim_cur = 300;
    raised.rlim_max = 300;

    errno = 0;

    VERIFY(setrlimit(
        RLIMIT_CPU, &raised
    ) == -1 && errno == EPERM);

    raised.rlim_cur = RES_MIB;
    raised.rlim_max = RES_MIB;

    errno = 0;

    VERIFY(setrlimit(
        RLIMIT_CORE, &raised
    ) == -1 && errno == EPERM);

    puts("RES_HARD_LIMIT_ESCALATION_DENIED");

    puts("RES_APPLICATION_PASS");

    _exit(0);
}

static void resources_cpu_child(void) {
    res_identity();

    /*
     * Use a shorter CPU budget for testing.
     * Production policy remains 120 seconds.
     */
    res_limit(RLIMIT_CPU, 1);
    res_limit(RLIMIT_CORE, 0);

    puts("RES_CPU_TEST_STARTED");

    volatile uint64_t counter = 0;

    for (;;) {
        counter++;
    }
}

static void resources_suite(void) {
    struct rlimit before;
    struct rlimit after;

    CHECK(getrlimit(
        RLIMIT_AS, &before
    ) == 0);

    fflush(NULL);

    pid_t pid = fork();

    CHECK(pid >= 0);

    if (pid == 0)
        resources_child();

    int status;

    CHECK(waitpid(pid, &status, 0) == pid);
    CHECK(WIFEXITED(status));
    CHECK(WEXITSTATUS(status) == 0);

    fflush(NULL);

    pid = fork();

    CHECK(pid >= 0);

    if (pid == 0)
        resources_cpu_child();

    CHECK(waitpid(pid, &status, 0) == pid);
    CHECK(WIFSIGNALED(status));
    CHECK(WTERMSIG(status) == SIGKILL);

    puts("RES_CPU_LIMIT_ENFORCED");

    CHECK(getrlimit(
        RLIMIT_AS, &after
    ) == 0);

    CHECK(before.rlim_cur == after.rlim_cur);
    CHECK(before.rlim_max == after.rlim_max);

    CHECK(geteuid() == 0);

    errno = 0;

    CHECK(waitpid(
        -1, &status, WNOHANG
    ) == -1 && errno == ECHILD);

    puts("RES_NO_ORPHAN_PROCESSES");
    puts("RES_SUPERVISOR_UNAFFECTED");
    puts("PHASE39C5_RESOURCES_PASS");
}

#endif
