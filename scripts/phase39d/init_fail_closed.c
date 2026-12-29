#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <errno.h>
#include <sys/stat.h>
#include <sys/mount.h>
#include <sys/wait.h>
#include <sys/reboot.h>
#include <sys/prctl.h>

static void finish(int success)
{
    puts(success
        ? "PHASE39D1D5C4E4C4D2_GUEST_PASS"
        : "PHASE39D1D5C4E4C4D2_GUEST_FAIL");

    fflush(NULL);
    sync();
    reboot(RB_POWER_OFF);

    for (;;) pause();
}

int main(void)
{
    setvbuf(stdout, NULL, _IONBF, 0);

    if (getpid() != 1)
        return 1;

    if (mount("proc", "/proc", "proc", 0, NULL) != 0) {
        perror("mount proc");
        finish(0);
    }

    if (mount("devtmpfs", "/dev", "devtmpfs", 0, NULL) != 0) {
        perror("mount devtmpfs");
        finish(0);
    }

    if (mkdir("/tmp/repados-rust-sandbox", 0700) != 0) {
        perror("mkdir sandbox");
        finish(0);
    }

    puts("AUTHENTICATED_TRANSFER_GUEST_READY");

    pid_t pid = fork();

    if (pid < 0)
        finish(0);

    if (pid == 0) {
        execl(
            "/graphics-fail-closed-supervisor",
            "/graphics-fail-closed-supervisor",
            (char *)NULL
        );

        _exit(127);
    }

    int status = 0;

    if (waitpid(pid, &status, 0) != pid)
        finish(0);

    if (!WIFEXITED(status) || WEXITSTATUS(status) != 0) {
        printf("SUPERVISOR_FAILED status=%d\n", status);
        finish(0);
    }

    puts("AUTHENTICATED_SUPERVISOR_EXIT_OK");

    if (getuid() != 0 || getgid() != 0)
        finish(0);

    if (prctl(PR_GET_SECCOMP, 0, 0, 0, 0) != 0)
        finish(0);

    puts("AUTHENTICATED_PARENT_IDENTITY_OK");

    if (rmdir("/tmp/repados-rust-sandbox") != 0)
        finish(0);

    errno = 0;

    if (waitpid(-1, &status, WNOHANG) != -1
        || errno != ECHILD)
        finish(0);

    puts("AUTHENTICATED_TRANSFER_NO_ORPHANS");

    finish(1);

    return 0;
}
