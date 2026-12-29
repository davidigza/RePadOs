#define _GNU_SOURCE

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#define CG "/sys/fs/cgroup"
#define GOOD CG "/repados-good"
#define BAD CG "/repados-bad"
#define MIB (1024UL * 1024UL)

static void finish(int ok)
{
    puts(ok
        ? "PHASE4E5D4BE_GUEST_PASS"
        : "PHASE4E5D4BE_GUEST_FAIL");

    fflush(NULL);
    sync();
    reboot(RB_POWER_OFF);

    for (;;) pause();
}

static void require(int condition, const char *reason)
{
    if (!condition) {
        fprintf(stderr,
            "OOM_TEST_ERROR %s errno=%d\n",
            reason, errno);
        finish(0);
    }
}

static void directory(const char *path)
{
    require(
        mkdir(path, 0755) == 0 || errno == EEXIST,
        path
    );
}

static void path_for(
    char *path,
    size_t size,
    const char *group,
    const char *file
)
{
    int n = snprintf(path, size, "%s/%s", group, file);

    require(n > 0 && (size_t)n < size, "path");
}

static void write_value(
    const char *group,
    const char *file,
    const char *value
)
{
    char path[512];

    path_for(path, sizeof(path), group, file);

    int fd = open(path, O_WRONLY | O_CLOEXEC);

    require(fd >= 0, path);

    size_t length = strlen(value);

    require(
        write(fd, value, length) == (ssize_t)length,
        path
    );

    require(close(fd) == 0, path);
}

static void read_value(
    const char *path,
    char *buffer,
    size_t capacity
)
{
    int fd = open(path, O_RDONLY | O_CLOEXEC);

    require(fd >= 0, path);

    ssize_t n = read(fd, buffer, capacity - 1);

    require(n >= 0, path);

    buffer[n] = '\0';

    close(fd);
}

static unsigned long long number(
    const char *group,
    const char *file
)
{
    char path[512];
    char buffer[256];

    path_for(path, sizeof(path), group, file);
    read_value(path, buffer, sizeof(buffer));

    return strtoull(buffer, NULL, 10);
}

static unsigned long long event(
    const char *group,
    const char *key
)
{
    char path[512];
    char name[128];
    unsigned long long value;

    path_for(
        path, sizeof(path),
        group, "memory.events"
    );

    FILE *file = fopen(path, "r");

    require(file != NULL, path);

    while (fscanf(file, "%127s %llu", name, &value) == 2) {
        if (strcmp(name, key) == 0) {
            fclose(file);
            return value;
        }
    }

    fclose(file);

    require(0, "missing memory event");

    return 0;
}

static void configure(const char *group)
{
    directory(group);

    write_value(group, "memory.max", "67108864");
    write_value(group, "memory.high", "50331648");
    write_value(group, "memory.swap.max", "0");
    write_value(group, "memory.oom.group", "1");
    write_value(group, "pids.max", "8");

    require(
        number(group, "memory.max") == 64 * MIB,
        "memory.max"
    );

    require(
        number(group, "memory.high") == 48 * MIB,
        "memory.high"
    );

    require(
        number(group, "memory.swap.max") == 0,
        "swap.max"
    );

    require(
        number(group, "memory.oom.group") == 1,
        "oom.group"
    );

    require(
        number(group, "pids.max") == 8,
        "pids.max"
    );

    require(event(group, "oom_kill") == 0,
        "initial oom_kill");

    printf("OOM_CGROUP_CONFIG_OK %s\n", group);
}

static void attach(const char *group, pid_t pid)
{
    char text[64];
    char path[128];
    char expected[512];
    char actual[512];

    snprintf(text, sizeof(text), "%d", (int)pid);

    write_value(group, "cgroup.procs", text);

    snprintf(
        path, sizeof(path),
        "/proc/%d/cgroup", (int)pid
    );

    read_value(path, actual, sizeof(actual));

    snprintf(
        expected, sizeof(expected),
        "0::%s\n", group + strlen(CG)
    );

    require(
        strcmp(actual, expected) == 0,
        "cgroup membership"
    );

    printf(
        "OOM_MEMBERSHIP_OK pid=%d group=%s\n",
        (int)pid, group
    );
}

static void send_byte(int fd, unsigned char byte)
{
    ssize_t n;

    do {
        n = write(fd, &byte, 1);
    } while (n < 0 && errno == EINTR);

    require(n == 1, "pipe write");
}

static unsigned char receive_byte(int fd)
{
    struct pollfd p = {
        .fd = fd,
        .events = POLLIN
    };

    require(
        poll(&p, 1, 10000) == 1,
        "pipe timeout"
    );

    unsigned char byte = 0;

    require(
        read(fd, &byte, 1) == 1,
        "pipe read"
    );

    return byte;
}

struct worker {
    pid_t pid;
    int command;
    int response;
};

static struct worker start_worker(
    const char *group,
    size_t bytes,
    int defective
)
{
    int command[2];
    int response[2];

    require(pipe2(command, O_CLOEXEC) == 0,
        "command pipe");

    require(pipe2(response, O_CLOEXEC) == 0,
        "response pipe");

    pid_t pid = fork();

    require(pid >= 0, "fork");

    if (pid == 0) {
        close(command[1]);
        close(response[0]);

        /*
         * Retain only the dedicated command and
         * response channels, plus standard I/O.
         */
        for (int fd = 3; fd < 1024; fd++) {
            if (fd != command[0] &&
                fd != response[1])
                close(fd);
        }

        unsigned char token;

        if (read(command[0], &token, 1) != 1 ||
            token != 0xA5)
            _exit(20);

        long page = sysconf(_SC_PAGESIZE);

        if (page <= 0)
            _exit(21);

        volatile unsigned char *memory = mmap(
            NULL,
            bytes,
            PROT_READ | PROT_WRITE,
            MAP_PRIVATE | MAP_ANONYMOUS,
            -1,
            0
        );

        if (memory == MAP_FAILED)
            _exit(22);

        /*
         * Touch every page to force real allocation.
         */
        for (size_t i = 0;
             i < bytes;
             i += (size_t)page) {
            memory[i] = 0x5A;
        }

        if (defective) {
            /*
             * Reaching this point means the expected
             * memory enforcement did not occur.
             */
            _exit(23);
        }

        token = 0x11;

        if (write(response[1], &token, 1) != 1)
            _exit(24);

        for (;;) {
            if (read(command[0], &token, 1) != 1)
                _exit(25);

            if (token == 0x33)
                break;

            if (token != 0x22)
                _exit(26);

            for (size_t i = 0;
                 i < bytes;
                 i += (size_t)page) {
                if (memory[i] != 0x5A)
                    _exit(27);
            }

            token = 0x44;

            if (write(response[1], &token, 1) != 1)
                _exit(28);
        }

        if (munmap((void *)memory, bytes) != 0)
            _exit(29);

        _exit(0);
    }

    close(command[0]);
    close(response[1]);

    /*
     * Attach and verify before allowing allocations.
     */
    attach(group, pid);

    struct worker worker = {
        .pid = pid,
        .command = command[1],
        .response = response[0]
    };

    send_byte(worker.command, 0xA5);

    return worker;
}

static int reap(struct worker *worker)
{
    int status = 0;
    pid_t result = 0;

    for (int attempt = 0; attempt < 1500; attempt++) {
        result = waitpid(
            worker->pid, &status, WNOHANG
        );

        if (result == worker->pid)
            break;

        if (result < 0 && errno != EINTR)
            require(0, "waitpid");

        usleep(10000);
    }

    require(
        result == worker->pid,
        "worker termination timeout"
    );

    close(worker->command);
    close(worker->response);

    return status;
}

static void verify_alive(struct worker *worker)
{
    int status = 0;

    require(
        waitpid(worker->pid, &status, WNOHANG) == 0,
        "healthy worker unexpectedly exited"
    );

    send_byte(worker->command, 0x22);

    require(
        receive_byte(worker->response) == 0x44,
        "healthy worker integrity"
    );
}

static void verify_empty(const char *group)
{
    require(
        number(group, "pids.current") == 0,
        "remaining processes"
    );

    char path[512];
    char buffer[512];

    path_for(
        path, sizeof(path),
        group, "cgroup.events"
    );

    read_value(path, buffer, sizeof(buffer));

    require(
        strstr(buffer, "populated 0\n") != NULL,
        "cgroup populated"
    );

    unsigned long long current = 0;

    for (int i = 0; i < 200; i++) {
        current = number(group, "memory.current");

        if (current <= 2 * MIB)
            break;

        usleep(10000);
    }

    require(
        current <= 2 * MIB,
        "unexpected residual memory"
    );

    printf(
        "OOM_CGROUP_EMPTY group=%s current=%llu\n",
        group, current
    );
}

int main(void)
{
    setvbuf(stdout, NULL, _IONBF, 0);

    require(getpid() == 1, "guest PID 1 required");

    directory("/proc");
    directory("/sys");
    directory("/dev");

    require(
        mount("proc", "/proc", "proc", 0, NULL) == 0,
        "mount proc"
    );

    require(
        mount("sysfs", "/sys", "sysfs", 0, NULL) == 0,
        "mount sysfs"
    );

    require(
        mount("devtmpfs", "/dev", "devtmpfs", 0, NULL) == 0,
        "mount devtmpfs"
    );

    require(
        mount(
            "cgroup2", CG, "cgroup2",
            MS_NOSUID | MS_NODEV | MS_NOEXEC,
            NULL
        ) == 0,
        "mount cgroup2"
    );

    write_value(
        CG, "cgroup.subtree_control",
        "+memory +pids"
    );

    configure(GOOD);
    configure(BAD);

    char membership[256];

    read_value(
        "/proc/self/cgroup",
        membership,
        sizeof(membership)
    );

    require(
        strcmp(membership, "0::/\n") == 0,
        "supervisor cgroup"
    );

    puts("OOM_SUPERVISOR_OUTSIDE_APPLICATIONS");

    struct worker good = start_worker(
        GOOD, 16 * MIB, 0
    );

    require(
        receive_byte(good.response) == 0x11,
        "healthy worker ready"
    );

    require(
        number(GOOD, "memory.current") >= 16 * MIB,
        "healthy memory accounting"
    );

    verify_alive(&good);

    puts("OOM_HEALTHY_APPLICATION_READY");

    struct worker bad = start_worker(
        BAD, 96 * MIB, 1
    );

    int status = reap(&bad);

    require(
        WIFSIGNALED(status) &&
        WTERMSIG(status) == SIGKILL,
        "expected OOM SIGKILL"
    );

    puts("OOM_DEFECTIVE_APPLICATION_SIGKILL");

    unsigned long long oom = event(BAD, "oom");
    unsigned long long killed = event(BAD, "oom_kill");
    unsigned long long maximum = event(BAD, "max");
    unsigned long long peak = number(BAD, "memory.peak");

    printf(
        "OOM_BAD_EVENTS oom=%llu kill=%llu "
        "max=%llu peak=%llu\n",
        oom, killed, maximum, peak
    );

    require(oom >= 1, "missing OOM event");
    require(killed >= 1, "missing OOM kill");
    require(maximum >= 1, "memory.max not reached");

    require(
        peak >= 60 * MIB &&
        peak < 96 * MIB,
        "unexpected peak memory"
    );

    puts("OOM_MEMORY_LIMIT_ENFORCED");

    verify_alive(&good);

    require(
        event(GOOD, "oom") == 0 &&
        event(GOOD, "oom_kill") == 0,
        "healthy application OOM"
    );

    puts("OOM_HEALTHY_APPLICATION_SURVIVED");
    puts("OOM_HEALTHY_MEMORY_INTEGRITY_OK");
    puts("OOM_SUPERVISOR_SURVIVED");

    verify_empty(BAD);

    /*
     * Remove the failed application's cgroup and
     * recreate it for a clean recovery session.
     */
    require(rmdir(BAD) == 0, "remove failed cgroup");

    configure(BAD);

    struct worker recovered = start_worker(
        BAD, 16 * MIB, 0
    );

    require(
        receive_byte(recovered.response) == 0x11,
        "recovered worker ready"
    );

    verify_alive(&recovered);
    verify_alive(&good);

    puts("OOM_RECOVERY_APPLICATION_READY");

    send_byte(recovered.command, 0x33);

    status = reap(&recovered);

    require(
        WIFEXITED(status) && WEXITSTATUS(status) == 0,
        "recovered worker exit"
    );

    require(
        event(BAD, "oom") == 0 &&
        event(BAD, "oom_kill") == 0,
        "recovery OOM"
    );

    puts("OOM_RECOVERY_SUCCESS");

    send_byte(good.command, 0x33);

    status = reap(&good);

    require(
        WIFEXITED(status) && WEXITSTATUS(status) == 0,
        "healthy worker exit"
    );

    puts("OOM_HEALTHY_APPLICATION_EXIT_OK");

    verify_empty(GOOD);
    verify_empty(BAD);

    errno = 0;

    require(
        waitpid(-1, &status, WNOHANG) == -1 &&
        errno == ECHILD,
        "remaining child"
    );

    puts("OOM_NO_ORPHANS");

    require(rmdir(GOOD) == 0, "remove good cgroup");
    require(rmdir(BAD) == 0, "remove bad cgroup");

    puts("OOM_CGROUPS_REMOVED");

    write_value(
        CG, "cgroup.subtree_control",
        "-memory -pids"
    );

    require(umount(CG) == 0, "unmount cgroup");

    puts("OOM_CGROUP_CLEANUP_OK");

    finish(1);
}
