#ifndef REPADOS_IDENTITY_H
#define REPADOS_IDENTITY_H

#include <grp.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <sys/resource.h>
#include <sys/prctl.h>
#include <errno.h>
#include <unistd.h>
#include <stdio.h>
#include <stdlib.h>

#define SANDBOX_UID 20001
#define SANDBOX_GID 20001

#define VERIFY(x) do { \
    if (!(x)) { \
        fprintf(stderr, \
            "IDENTITY_FAIL line=%d errno=%d\n", \
            __LINE__, errno); \
        _exit(90); \
    } \
} while (0)

static void identity_child(void) {
    VERIFY(getuid() == 0);
    VERIFY(geteuid() == 0);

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

    uid_t ur, ue, us;
    gid_t gr, ge, gs;

    VERIFY(getresuid(&ur, &ue, &us) == 0);
    VERIFY(getresgid(&gr, &ge, &gs) == 0);

    VERIFY(ur == SANDBOX_UID);
    VERIFY(ue == SANDBOX_UID);
    VERIFY(us == SANDBOX_UID);

    VERIFY(gr == SANDBOX_GID);
    VERIFY(ge == SANDBOX_GID);
    VERIFY(gs == SANDBOX_GID);

    VERIFY(getgroups(0, NULL) == 0);

    puts("IDENTITY_OK uid=20001 gid=20001");

    VERIFY(prctl(
        PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0
    ) == 0);

    VERIFY(prctl(
        PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0
    ) == 1);

    puts("NO_NEW_PRIVS_OK");

    struct rlimit core = {0, 0};
    struct rlimit actual;

    VERIFY(setrlimit(RLIMIT_CORE, &core) == 0);
    VERIFY(getrlimit(RLIMIT_CORE, &actual) == 0);
    VERIFY(actual.rlim_cur == 0);
    VERIFY(actual.rlim_max == 0);

    puts("CORE_DUMP_LIMIT_OK");

    errno = 0;
    VERIFY(setuid(0) == -1 && errno == EPERM);

    errno = 0;
    VERIFY(setgid(0) == -1 && errno == EPERM);

    errno = 0;
    VERIFY(setresuid(0, 0, 0) == -1
           && errno == EPERM);

    errno = 0;
    VERIFY(setresgid(0, 0, 0) == -1
           && errno == EPERM);

    errno = 0;
    VERIFY(setgroups(0, NULL) == -1
           && errno == EPERM);

    errno = 0;
    VERIFY(prctl(
        PR_SET_NO_NEW_PRIVS, 0, 0, 0, 0
    ) == -1 && errno == EINVAL);

    VERIFY(geteuid() == SANDBOX_UID);
    VERIFY(getegid() == SANDBOX_GID);

    puts("PRIVILEGE_REGAIN_DENIED");
    puts("IDENTITY_CHILD_PASS");

    _exit(0);
}

static void identity_suite(void) {
    fflush(NULL);

    pid_t pid = fork();
    CHECK(pid >= 0);

    if (pid == 0) {
        identity_child();
    }

    int status;
    CHECK(waitpid(pid, &status, 0) == pid);
    CHECK(WIFEXITED(status));
    CHECK(WEXITSTATUS(status) == 0);

    CHECK(getuid() == 0);
    CHECK(geteuid() == 0);

    puts("SUPERVISOR_IDENTITY_PRESERVED");
    puts("PHASE39C3B_IDENTITY_PASS");
}

#endif
