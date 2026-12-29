#ifndef REPADOS_GRAPHICS_MEMORY_H
#define REPADOS_GRAPHICS_MEMORY_H

#include <stdint.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <fcntl.h>
#include <errno.h>
#include <unistd.h>

#define GM_WIDTH 1536U
#define GM_HEIGHT 2048U
#define GM_STRIDE (GM_WIDTH * 4U)
#define GM_SIZE ((size_t)GM_STRIDE * GM_HEIGHT)

_Static_assert(
    GM_SIZE == 12582912,
    "Invalid surface size"
);

static uint32_t gm_pixel(uint32_t x, uint32_t y) {
    return 0xff000000U |
        ((x & 255U) << 16) |
        ((y & 255U) << 8) |
        ((x ^ y) & 255U);
}

static int gm_validate(int fd) {
    struct stat info;

    if (fstat(fd, &info) != 0)
        return 0;

    if (!S_ISREG(info.st_mode))
        return 0;

    if (info.st_size != (off_t)GM_SIZE)
        return 0;

    int flags = fcntl(fd, F_GETFD);

    if (flags < 0 || !(flags & FD_CLOEXEC))
        return 0;

    int required =
        F_SEAL_WRITE |
        F_SEAL_GROW |
        F_SEAL_SHRINK |
        F_SEAL_SEAL;

    int seals = fcntl(fd, F_GET_SEALS);

    return seals >= 0 &&
        (seals & required) == required;
}

static void gm_producer(
    int socket_fd,
    int parent_socket
) {
    VERIFY(close(parent_socket) == 0);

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

    int fd = memfd_create(
        "repados-graphics-surface",
        MFD_CLOEXEC | MFD_ALLOW_SEALING
    );

    VERIFY(fd >= 0);
    VERIFY(ftruncate(fd, GM_SIZE) == 0);

    uint32_t *pixels = mmap(
        NULL,
        GM_SIZE,
        PROT_READ | PROT_WRITE,
        MAP_SHARED,
        fd,
        0
    );

    VERIFY(pixels != MAP_FAILED);

    for (uint32_t y = 0; y < GM_HEIGHT; y++) {
        for (uint32_t x = 0; x < GM_WIDTH; x++) {
            pixels[
                (size_t)y * GM_WIDTH + x
            ] = gm_pixel(x, y);
        }
    }

    puts("GM_FULL_SURFACE_RENDERED");

    errno = 0;

    VERIFY(fcntl(
        fd, F_ADD_SEALS, F_SEAL_WRITE
    ) == -1 && errno == EBUSY);

    puts("GM_ACTIVE_WRITABLE_MAPPING_DETECTED");

    VERIFY(munmap(pixels, GM_SIZE) == 0);

    VERIFY(fcntl(
        fd,
        F_ADD_SEALS,
        F_SEAL_WRITE |
        F_SEAL_GROW |
        F_SEAL_SHRINK |
        F_SEAL_SEAL
    ) == 0);

    VERIFY(gm_validate(fd));

    puts("GM_IMMUTABLE_SURFACE_OK");

    VERIFY(fd_send(socket_fd, &fd, 1) == 0);

    puts("GM_DESCRIPTOR_TRANSFERRED");

    VERIFY(close(fd) == 0);

    char ack = 0;

    VERIFY(read(socket_fd, &ack, 1) == 1);
    VERIFY(ack == 'A');

    puts("GM_COMPOSITOR_ACK_OK");

    VERIFY(close(socket_fd) == 0);

    puts("GM_PRODUCER_PASS");

    _exit(0);
}

static void graphics_memory_suite(void) {
    int pair[2];

    CHECK(socketpair(
        AF_UNIX,
        SOCK_SEQPACKET | SOCK_CLOEXEC,
        0,
        pair
    ) == 0);

    fflush(NULL);

    pid_t pid = fork();

    CHECK(pid >= 0);

    if (pid == 0)
        gm_producer(pair[1], pair[0]);

    CHECK(close(pair[1]) == 0);

    int fd = fd_receive(pair[0]);

    CHECK(fd >= 0);
    CHECK(gm_validate(fd));

    puts("GM_COMPOSITOR_DESCRIPTOR_VALID");

    const uint32_t *pixels = mmap(
        NULL,
        GM_SIZE,
        PROT_READ,
        MAP_SHARED,
        fd,
        0
    );

    CHECK(pixels != MAP_FAILED);

    puts("GM_READONLY_MAPPING_OK");

    size_t verified = 0;

    for (uint32_t y = 0; y < GM_HEIGHT; y++) {
        for (uint32_t x = 0; x < GM_WIDTH; x++) {
            CHECK(
                pixels[
                    (size_t)y * GM_WIDTH + x
                ] == gm_pixel(x, y)
            );

            verified++;
        }
    }

    CHECK(verified == 3145728U);

    printf(
        "GM_PIXEL_INTEGRITY_OK pixels=%zu bytes=%zu\n",
        verified,
        GM_SIZE
    );

    errno = 0;

    void *writable = mmap(
        NULL,
        GM_SIZE,
        PROT_READ | PROT_WRITE,
        MAP_SHARED,
        fd,
        0
    );

    CHECK(writable == MAP_FAILED);
    CHECK(errno == EPERM);

    puts("GM_WRITABLE_MAPPING_DENIED");

    errno = 0;

    CHECK(mprotect(
        (void *)pixels,
        GM_SIZE,
        PROT_READ | PROT_WRITE
    ) == -1);

    CHECK(errno == EACCES || errno == EPERM);

    puts("GM_MPROTECT_ESCALATION_DENIED");

    errno = 0;

    CHECK(pwrite(fd, "FAIL", 4, 0) == -1);
    CHECK(errno == EPERM);

    puts("GM_DIRECT_MUTATION_DENIED");

    errno = 0;

    CHECK(ftruncate(fd, GM_SIZE + 4096) == -1);
    CHECK(errno == EPERM);

    errno = 0;

    CHECK(ftruncate(fd, GM_SIZE - 4096) == -1);
    CHECK(errno == EPERM);

    puts("GM_RESIZE_DENIED");

    CHECK(munmap(
        (void *)pixels, GM_SIZE
    ) == 0);

    CHECK(close(fd) == 0);

    CHECK(send(
        pair[0], "A", 1, MSG_NOSIGNAL
    ) == 1);

    CHECK(close(pair[0]) == 0);

    int status;

    CHECK(waitpid(pid, &status, 0) == pid);
    CHECK(WIFEXITED(status));
    CHECK(WEXITSTATUS(status) == 0);

    puts("GM_RESOURCES_CLEANED");
    puts("PHASE39C4C_GRAPHICS_MEMORY_PASS");
}

#endif
