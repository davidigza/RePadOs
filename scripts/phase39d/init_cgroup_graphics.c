#define _GNU_SOURCE

#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>

#define CG "/sys/fs/cgroup"
#define APP CG "/repados-probe"

static void finish(int ok)
{
    puts(ok
        ? "PHASE4E5D3C_GUEST_PASS"
        : "PHASE4E5D3C_GUEST_FAIL");

    fflush(NULL);
    sync();
    reboot(RB_POWER_OFF);

    for (;;) pause();
}

static void require(int condition, const char *reason)
{
    if (!condition) {
        fprintf(stderr,
            "CGROUP_INIT_ERROR %s errno=%d\n",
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

static void write_value(
    const char *path,
    const char *value
)
{
    int fd = open(path, O_WRONLY | O_CLOEXEC);

    require(fd >= 0, path);

    size_t length = strlen(value);

    require(
        write(fd, value, length) == (ssize_t)length,
        path
    );

    require(close(fd) == 0, path);

    printf("CGROUP_CONFIG %s=%s\n", path, value);
}

static void show_file(const char *path)
{
    FILE *file = fopen(path, "r");

    require(file != NULL, path);

    printf("CGROUP_FILE %s\n", path);

    char line[512];

    while (fgets(line, sizeof(line), file))
        fputs(line, stdout);

    require(!ferror(file), path);
    fclose(file);
}

int main(void)
{
    setvbuf(stdout, NULL, _IONBF, 0);

    require(getpid() == 1, "PID 1 required");

    directory("/proc");
    directory("/sys");
    directory("/dev");
    directory("/tmp");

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

    directory("/tmp/repados-rust-sandbox");

    require(
        mount("cgroup2", CG, "cgroup2", 0, NULL) == 0,
        "mount cgroup2"
    );

    show_file(CG "/cgroup.controllers");

    write_value(
        CG "/cgroup.subtree_control",
        "+memory +pids"
    );

    directory(APP);

    write_value(APP "/memory.max", "67108864");
    write_value(APP "/memory.high", "50331648");
    write_value(APP "/memory.swap.max", "0");
    write_value(APP "/memory.oom.group", "1");
    write_value(APP "/pids.max", "8");

    puts("CGROUP_GRAPHICS_ENVIRONMENT_READY");

    pid_t pid = fork();

    require(pid >= 0, "fork supervisor");

    if (pid == 0) {
        execl(
            "/graphics-cgroup-supervisor",
            "graphics-cgroup-supervisor",
            (char *)NULL
        );

        perror("exec supervisor");
        _exit(127);
    }

    int status = 0;
    pid_t result;

    do {
        result = waitpid(pid, &status, 0);
    } while (result < 0 && errno == EINTR);

    require(result == pid, "wait supervisor");

    printf("CGROUP_SUPERVISOR_WAIT status=%d\n", status);

    show_file(APP "/memory.current");
    show_file(APP "/memory.peak");
    show_file(APP "/memory.events");
    show_file(APP "/cgroup.events");
    show_file(APP "/pids.current");

    require(
        WIFEXITED(status) && WEXITSTATUS(status) == 0,
        "supervisor failed"
    );

    errno = 0;

    require(
        waitpid(-1, &status, WNOHANG) == -1
            && errno == ECHILD,
        "unexpected remaining children"
    );

    puts("CGROUP_INIT_NO_CHILDREN");

    require(rmdir(APP) == 0, "remove app cgroup");

    puts("CGROUP_REMOVED_OK");

    finish(1);
}
