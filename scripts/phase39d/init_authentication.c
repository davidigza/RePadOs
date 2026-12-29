#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <errno.h>
#include <sys/mount.h>
#include <sys/wait.h>
#include <sys/reboot.h>

static void finish(int success)
{
    puts(success
        ? "PHASE39D1D5C4E3B_GUEST_PASS"
        : "PHASE39D1D5C4E3B_GUEST_FAIL");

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

    puts("AUTHENTICATION_GUEST_READY");

    pid_t pid = fork();

    if (pid < 0)
        finish(0);

    if (pid == 0) {
        execl(
            "/authentication-tests",
            "/authentication-tests",
            "--test-threads=1",
            "--nocapture",
            (char *)NULL
        );

        _exit(127);
    }

    int status = 0;

    if (waitpid(pid, &status, 0) != pid)
        finish(0);

    if (!WIFEXITED(status) || WEXITSTATUS(status) != 0)
        finish(0);

    puts("AUTHENTICATION_TESTS_OK");

    errno = 0;

    if (waitpid(-1, &status, WNOHANG) != -1
        || errno != ECHILD)
        finish(0);

    puts("AUTHENTICATION_NO_ORPHANS");

    finish(1);

    return 0;
}
