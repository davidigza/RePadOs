#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <sys/mount.h>
#include <sys/wait.h>
#include <sys/reboot.h>

static void finish(int success)
{
    puts(success
        ? "PHASE39D1D5C4E4C4C_GUEST_PASS"
        : "PHASE39D1D5C4E4C4C_GUEST_FAIL");

    fflush(NULL);
    sync();
    reboot(RB_POWER_OFF);

    for (;;) pause();
}

int main(void)
{
    setvbuf(stdout, NULL, _IONBF, 0);

    if (mount("proc", "/proc", "proc", 0, NULL) != 0) {
        perror("mount proc");
        finish(0);
    }


    if (mount("devtmpfs", "/dev", "devtmpfs", 0, NULL) != 0) {
        perror("mount devtmpfs");
        finish(0);
    }

    struct stat null_info;

    if (stat("/dev/null", &null_info) != 0) {
        perror("stat /dev/null");
        finish(0);
    }

    if (!S_ISCHR(null_info.st_mode)) {
        puts("DEV_NULL_NOT_CHARACTER_DEVICE");
        finish(0);
    }

    int null_fd = open("/dev/null", O_RDWR);

    if (null_fd < 0) {
        perror("open /dev/null");
        finish(0);
    }

    close(null_fd);

    puts("DEV_NULL_VERIFIED");

    if (access("/bin/sleep", X_OK) != 0) {
        perror("access /bin/sleep");
        finish(0);
    }

    puts("SLEEP_EXECUTABLE_VERIFIED");

    puts("CHILD_GUARD_GUEST_READY");


    pid_t pid = fork();

    if (pid < 0) {
        perror("fork");
        finish(0);
    }

    if (pid == 0) {
        execl(
            "/child-guard-tests",
            "/child-guard-tests",
            "--test-threads=1",
            "--nocapture",
            (char *)NULL
        );

        perror("exec");
        _exit(127);
    }

    int status = 0;
    pid_t result;

    do {
        result = waitpid(pid, &status, 0);
    } while (result < 0 && errno == EINTR);

    if (result != pid ||
        !WIFEXITED(status) ||
        WEXITSTATUS(status) != 0) {
        finish(0);
    }

    puts("CHILD_GUARD_TESTS_OK");

    errno = 0;

    result = waitpid(-1, &status, WNOHANG);

    if (result != -1 || errno != ECHILD) {
        puts("UNEXPECTED_CHILD_PROCESS");
        finish(0);
    }

    puts("CHILD_GUARD_NO_ORPHANS");

    finish(1);
}
