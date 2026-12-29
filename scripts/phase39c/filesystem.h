#ifndef REPADOS_FILESYSTEM_H
#define REPADOS_FILESYSTEM_H

#include <sched.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <fcntl.h>
#include <errno.h>
#include <unistd.h>
#include <string.h>

#define FS_ROOT "/tmp/repados-fs-sandbox"

static void fs_create_file(
    const char *path,
    const char *content
) {
    int fd = open(
        path,
        O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC,
        0600
    );

    VERIFY(fd >= 0);

    size_t size = strlen(content);

    VERIFY(write(fd, content, size) == (ssize_t)size);
    VERIFY(close(fd) == 0);
}

static void fs_expect_missing(const char *path) {
    errno = 0;

    int fd = open(path, O_RDONLY | O_CLOEXEC);

    if (fd >= 0) {
        close(fd);
        _exit(101);
    }

    VERIFY(errno == ENOENT);
}

static void filesystem_child(void) {
    VERIFY(geteuid() == 0);

    VERIFY(unshare(CLONE_NEWNS) == 0);

    VERIFY(mount(
        NULL, "/", NULL,
        MS_REC | MS_PRIVATE, NULL
    ) == 0);

    puts("FS_MOUNT_NAMESPACE_OK");

    VERIFY(mount(
        "tmpfs",
        FS_ROOT,
        "tmpfs",
        MS_NOSUID | MS_NODEV | MS_NOEXEC,
        "size=16m,mode=0755"
    ) == 0);

    VERIFY(mkdir(FS_ROOT "/data", 0700) == 0);
    VERIFY(mkdir(FS_ROOT "/tmp", 0700) == 0);

    VERIFY(chown(
        FS_ROOT "/data",
        SANDBOX_UID, SANDBOX_GID
    ) == 0);

    VERIFY(chown(
        FS_ROOT "/tmp",
        SANDBOX_UID, SANDBOX_GID
    ) == 0);

    struct statvfs fs;

    VERIFY(statvfs(FS_ROOT, &fs) == 0);
    VERIFY(fs.f_flag & ST_NOSUID);
    VERIFY(fs.f_flag & ST_NODEV);
    VERIFY(fs.f_flag & ST_NOEXEC);

    puts("FS_PRIVATE_TMPFS_OK");

    /*
     * Close all inherited descriptors except
     * the controlled test console.
     */
    VERIFY(syscall(
        __NR_close_range, 3U, ~0U, 0U
    ) == 0);

    VERIFY(chdir(FS_ROOT) == 0);
    VERIFY(chroot(".") == 0);
    VERIFY(chdir("/") == 0);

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

    puts("FS_ROOT_ISOLATED");

    fs_create_file(
        "/data/private.txt",
        "RePadOS private application data"
    );

    int fd = open(
        "/data/private.txt",
        O_RDONLY | O_CLOEXEC
    );

    VERIFY(fd >= 0);

    char buffer[128] = {0};

    VERIFY(read(fd, buffer, sizeof(buffer)) > 0);

    VERIFY(strcmp(
        buffer,
        "RePadOS private application data"
    ) == 0);

    VERIFY(close(fd) == 0);

    puts("FS_PRIVATE_DATA_RW_OK");

    fs_create_file("/tmp/cache.txt", "temporary");

    VERIFY(unlink("/tmp/cache.txt") == 0);

    puts("FS_PRIVATE_TEMP_OK");

    fs_expect_missing("/dev/null");
    fs_expect_missing("/proc/self/status");
    fs_expect_missing("/sys/kernel");
    fs_expect_missing("/usr/bin/repados-system");

    puts("FS_SYSTEM_PATHS_HIDDEN");

    fs_expect_missing(
        "/tmp/repados-supervisor-secret"
    );

    fs_expect_missing(
        "/../../tmp/repados-supervisor-secret"
    );

    puts("FS_SUPERVISOR_DATA_HIDDEN");

    errno = 0;

    VERIFY(open(
        "/unauthorized.txt",
        O_WRONLY | O_CREAT | O_CLOEXEC,
        0600
    ) == -1 && errno == EACCES);

    puts("FS_ROOT_WRITE_DENIED");

    errno = 0;

    VERIFY(chroot("/") == -1 && errno == EPERM);

    puts("FS_CHROOT_CHANGE_DENIED");

    errno = 0;

    VERIFY(mount(
        "tmpfs", "/tmp", "tmpfs", 0, NULL
    ) == -1 && errno == EPERM);

    puts("FS_MOUNT_DENIED");

    errno = 0;

    VERIFY(unshare(CLONE_NEWNS) == -1
           && errno == EPERM);

    puts("FS_NAMESPACE_CHANGE_DENIED");

    VERIFY(unlink("/data/private.txt") == 0);

    puts("FILESYSTEM_CHILD_PASS");

    _exit(0);
}

static void filesystem_suite(void) {
    CHECK(mkdir(FS_ROOT, 0755) == 0);

    fs_create_file(
        "/tmp/repados-supervisor-secret",
        "supervisor-only fixture"
    );

    fflush(NULL);

    pid_t pid = fork();

    CHECK(pid >= 0);

    if (pid == 0)
        filesystem_child();

    int status;

    CHECK(waitpid(pid, &status, 0) == pid);
    CHECK(WIFEXITED(status));
    CHECK(WEXITSTATUS(status) == 0);

    CHECK(access("/proc/self/status", F_OK) == 0);
    CHECK(access("/dev/null", F_OK) == 0);

    CHECK(access(
        "/tmp/repados-supervisor-secret",
        F_OK
    ) == 0);

    CHECK(access(FS_ROOT "/data", F_OK) == -1);
    CHECK(errno == ENOENT);

    CHECK(rmdir(FS_ROOT) == 0);

    CHECK(unlink(
        "/tmp/repados-supervisor-secret"
    ) == 0);

    puts("FS_SUPERVISOR_UNAFFECTED");
    puts("FS_NAMESPACE_CLEANUP_OK");
    puts("PHASE39C3D_FILESYSTEM_PASS");
}

#endif
