#ifndef REPADOS_DESCRIPTORS_H
#define REPADOS_DESCRIPTORS_H

#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <sys/mman.h>
#include <fcntl.h>
#include <unistd.h>
#include <string.h>
#include <errno.h>

#define FD_MAX 8
#define FD_EXPECTED_SIZE 4096

static int fd_send(
    int socket_fd,
    const int *fds,
    size_t count
) {
    if (count == 0 || count > FD_MAX)
        return -1;

    char payload = 'R';

    struct iovec iov = {
        .iov_base = &payload,
        .iov_len = 1
    };

    union {
        struct cmsghdr align;
        unsigned char bytes[
            CMSG_SPACE(sizeof(int) * FD_MAX)
        ];
    } control = {0};

    struct msghdr message = {
        .msg_iov = &iov,
        .msg_iovlen = 1,
        .msg_control = control.bytes,
        .msg_controllen =
            CMSG_SPACE(sizeof(int) * count)
    };

    struct cmsghdr *header =
        CMSG_FIRSTHDR(&message);

    header->cmsg_level = SOL_SOCKET;
    header->cmsg_type = SCM_RIGHTS;
    header->cmsg_len =
        CMSG_LEN(sizeof(int) * count);

    memcpy(
        CMSG_DATA(header),
        fds,
        sizeof(int) * count
    );

    return sendmsg(
        socket_fd,
        &message,
        MSG_NOSIGNAL
    ) == 1 ? 0 : -1;
}

static int fd_receive(int socket_fd) {
    char payload = 0;

    struct iovec iov = {
        .iov_base = &payload,
        .iov_len = 1
    };

    union {
        struct cmsghdr align;
        unsigned char bytes[
            CMSG_SPACE(sizeof(int) * FD_MAX)
        ];
    } control = {0};

    struct msghdr message = {
        .msg_iov = &iov,
        .msg_iovlen = 1,
        .msg_control = control.bytes,
        .msg_controllen = sizeof(control.bytes)
    };

    ssize_t received = recvmsg(
        socket_fd,
        &message,
        MSG_CMSG_CLOEXEC
    );

    if (received < 0)
        return -1;

    int accepted = -1;
    size_t count = 0;

    int invalid =
        received != 1 ||
        payload != 'R' ||
        (message.msg_flags &
            (MSG_CTRUNC | MSG_TRUNC));

    for (
        struct cmsghdr *header =
            CMSG_FIRSTHDR(&message);
        header != NULL;
        header = CMSG_NXTHDR(
            &message, header
        )
    ) {
        if (
            header->cmsg_level != SOL_SOCKET ||
            header->cmsg_type != SCM_RIGHTS ||
            header->cmsg_len < CMSG_LEN(0)
        ) {
            invalid = 1;
            continue;
        }

        size_t bytes =
            header->cmsg_len - CMSG_LEN(0);

        if (bytes % sizeof(int))
            invalid = 1;

        for (
            size_t i = 0;
            i < bytes / sizeof(int);
            i++
        ) {
            int fd;

            memcpy(
                &fd,
                CMSG_DATA(header)
                    + i * sizeof(int),
                sizeof(fd)
            );

            count++;

            if (count == 1)
                accepted = fd;
            else
                close(fd);
        }
    }

    if (invalid || count != 1) {
        if (accepted >= 0)
            close(accepted);

        errno = EPROTO;
        return -1;
    }

    return accepted;
}

static int fd_validate(int fd) {
    struct stat info;

    if (fstat(fd, &info) != 0)
        return 0;

    if (!S_ISREG(info.st_mode))
        return 0;

    if (info.st_size != FD_EXPECTED_SIZE)
        return 0;

    int flags = fcntl(fd, F_GETFD);

    if (flags < 0 || !(flags & FD_CLOEXEC))
        return 0;

    int seals = fcntl(fd, F_GET_SEALS);

    int required =
        F_SEAL_WRITE |
        F_SEAL_GROW |
        F_SEAL_SHRINK |
        F_SEAL_SEAL;

    if (seals < 0 ||
        (seals & required) != required)
        return 0;

    return 1;
}

static int fd_create_fixture(size_t size) {
    int fd = memfd_create(
        "repados-fd-test",
        MFD_CLOEXEC | MFD_ALLOW_SEALING
    );

    CHECK(fd >= 0);
    CHECK(ftruncate(fd, size) == 0);
    CHECK(pwrite(fd, "RPAD", 4, 0) == 4);

    CHECK(fcntl(
        fd,
        F_ADD_SEALS,
        F_SEAL_WRITE |
        F_SEAL_GROW |
        F_SEAL_SHRINK |
        F_SEAL_SEAL
    ) == 0);

    return fd;
}

static void fd_child(
    int socket_fd,
    int parent_socket
) {
    VERIFY(close(parent_socket) == 0);

    /*
     * Retain only the controlled IPC channel
     * and test console.
     */
    if (socket_fd != 3) {
        VERIFY(dup3(
            socket_fd, 3, O_CLOEXEC
        ) == 3);

        VERIFY(close(socket_fd) == 0);
    }

    socket_fd = 3;

    VERIFY(syscall(
        __NR_close_range, 4U, ~0U, 0U
    ) == 0);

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

    VERIFY(fcntl(4, F_GETFD) == -1);
    VERIFY(errno == EBADF);

    puts("FD_INHERITED_RESOURCES_CLOSED");

    int fd = fd_receive(socket_fd);

    VERIFY(fd >= 0);
    VERIFY(fd_validate(fd));

    char data[4];

    VERIFY(pread(fd, data, 4, 0) == 4);
    VERIFY(memcmp(data, "RPAD", 4) == 0);

    puts("FD_AUTHORIZED_RESOURCE_OK");
    puts("FD_CLOEXEC_OK");

    errno = 0;

    VERIFY(pwrite(
        fd, "FAIL", 4, 0
    ) == -1 && errno == EPERM);

    errno = 0;

    VERIFY(ftruncate(
        fd, 8192
    ) == -1 && errno == EPERM);

    puts("FD_SEALED_MUTATION_DENIED");

    VERIFY(close(fd) == 0);

    fd = fd_receive(socket_fd);

    VERIFY(fd >= 0);
    VERIFY(!fd_validate(fd));
    VERIFY(close(fd) == 0);

    puts("FD_WRONG_SIZE_DENIED");

    fd = fd_receive(socket_fd);

    VERIFY(fd >= 0);
    VERIFY(!fd_validate(fd));
    VERIFY(close(fd) == 0);

    puts("FD_WRONG_TYPE_DENIED");

    errno = 0;

    VERIFY(fd_receive(socket_fd) == -1);
    VERIFY(errno == EPROTO);

    puts("FD_MULTIPLE_DESCRIPTORS_DENIED");

    errno = 0;

    VERIFY(fd_receive(socket_fd) == -1);
    VERIFY(errno == EPROTO);

    puts("FD_MISSING_DESCRIPTOR_DENIED");

    fd = fd_receive(socket_fd);

    VERIFY(fd >= 0);
    VERIFY(!fd_validate(fd));
    VERIFY(close(fd) == 0);

    puts("FD_UNSEALED_RESOURCE_DENIED");

    VERIFY(fcntl(4, F_GETFD) == -1);
    VERIFY(errno == EBADF);

    puts("FD_REJECTED_RESOURCES_CLEANED");

    VERIFY(close(socket_fd) == 0);

    puts("FD_CHILD_PASS");

    _exit(0);
}

static void descriptors_suite(void) {
    int pair[2];

    CHECK(socketpair(
        AF_UNIX,
        SOCK_SEQPACKET | SOCK_CLOEXEC,
        0,
        pair
    ) == 0);

    int valid = fd_create_fixture(4096);
    int wrong_size = fd_create_fixture(8192);

    int wrong_type = open(
        "/dev/null",
        O_RDONLY | O_CLOEXEC
    );

    CHECK(wrong_type >= 0);

    int unsealed = memfd_create(
        "repados-unsealed-test",
        MFD_CLOEXEC | MFD_ALLOW_SEALING
    );

    CHECK(unsealed >= 0);
    CHECK(ftruncate(unsealed, 4096) == 0);

    fflush(NULL);

    pid_t pid = fork();

    CHECK(pid >= 0);

    if (pid == 0)
        fd_child(pair[1], pair[0]);

    CHECK(close(pair[1]) == 0);

    CHECK(fd_send(pair[0], &valid, 1) == 0);

    CHECK(fd_send(
        pair[0], &wrong_size, 1
    ) == 0);

    CHECK(fd_send(
        pair[0], &wrong_type, 1
    ) == 0);

    int multiple[2] = {valid, wrong_size};

    CHECK(fd_send(
        pair[0], multiple, 2
    ) == 0);

    CHECK(send(
        pair[0], "R", 1, MSG_NOSIGNAL
    ) == 1);

    CHECK(fd_send(
        pair[0], &unsealed, 1
    ) == 0);

    CHECK(close(valid) == 0);
    CHECK(close(wrong_size) == 0);
    CHECK(close(wrong_type) == 0);
    CHECK(close(unsealed) == 0);
    CHECK(close(pair[0]) == 0);

    int status;

    CHECK(waitpid(pid, &status, 0) == pid);
    CHECK(WIFEXITED(status));
    CHECK(WEXITSTATUS(status) == 0);

    CHECK(geteuid() == 0);

    puts("FD_SUPERVISOR_UNAFFECTED");
    puts("PHASE39C4B_DESCRIPTORS_PASS");
}

#endif
