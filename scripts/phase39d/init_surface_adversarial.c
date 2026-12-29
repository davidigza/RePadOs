#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <errno.h>

static void finish(int success) {
    puts(success
        ? "PHASE39D1D5B5B_GUEST_PASS"
        : "PHASE39D1D5B5B_GUEST_FAIL");
    fflush(NULL);
    sync();
    reboot(RB_POWER_OFF);
    for (;;) pause();
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);

    if (getpid() != 1)
        return 1;

    if (mount("proc", "/proc", "proc",
              MS_NOSUID | MS_NODEV | MS_NOEXEC,
              NULL) != 0) {
        perror("mount proc");
        finish(0);
    }

    puts("SURFACE_LINUX_GUEST_READY");

    pid_t pid = fork();

    if (pid < 0) {
        perror("fork");
        finish(0);
    }

    if (pid == 0) {
        execl(
            "/surface-tests",
            "surface-tests",
            "--test-threads=1",
            "--nocapture",
            (char *)NULL
        );

        perror("exec");
        _exit(127);
    }

    int status = 0;

    if (waitpid(pid, &status, 0) != pid)
        finish(0);

    if (!WIFEXITED(status)
        || WEXITSTATUS(status) != 0)
        finish(0);

    puts("SURFACE_LINUX_TESTS_OK");

    errno = 0;

    if (waitpid(-1, &status, WNOHANG) != -1
        || errno != ECHILD)
        finish(0);

    puts("SURFACE_NO_ORPHANS");

    finish(1);
    return 0;
}
