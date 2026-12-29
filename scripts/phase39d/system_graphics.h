
#include <sys/wait.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <stdint.h>
#include <signal.h>

#define SG_BYTES (1536U * 2048U * 4U)

static void sg_transfer(
    int fd, void *buffer, size_t size, int writing
) {
    unsigned char *p = buffer;

    while (size > 0) {
        ssize_t n = writing
            ? write(fd, p, size)
            : read(fd, p, size);

        if (n < 0 && errno == EINTR)
            continue;

        CHECK(n > 0);

        p += n;
        size -= (size_t)n;
    }
}

static void sg_send(
    int fd, uint16_t kind, uint32_t id,
    const void *payload, uint32_t size
) {
    unsigned char header[16] = {
        'R', 'P', 'A', 'D', 1, 0
    };

    memcpy(header + 6, &kind, 2);
    memcpy(header + 8, &id, 4);
    memcpy(header + 12, &size, 4);

    sg_transfer(fd, header, 16, 1);

    if (size)
        sg_transfer(fd, (void *)payload, size, 1);
}

static void sg_expect(
    int fd, uint16_t kind, uint32_t id,
    const char *expected
) {
    unsigned char header[16];
    uint16_t actual_kind;
    uint32_t actual_id, size;

    sg_transfer(fd, header, 16, 0);

    CHECK(memcmp(header, "RPAD", 4) == 0);
    CHECK(header[4] == 1 && header[5] == 0);

    memcpy(&actual_kind, header + 6, 2);
    memcpy(&actual_id, header + 8, 4);
    memcpy(&size, header + 12, 4);

    CHECK(actual_kind == kind);
    CHECK(actual_id == id);
    CHECK(size == strlen(expected));
    CHECK(size < 128);

    char payload[128] = {0};

    if (size)
        sg_transfer(fd, payload, size, 0);

    CHECK(memcmp(payload, expected, size) == 0);
}

static void sg_frame(
    int fd, uint32_t id, unsigned char *pixels
) {
    sg_expect(fd, 6, id, "RGBA8888/1536x2048");
    sg_transfer(fd, pixels, SG_BYTES, 0);

    for (size_t i = 3; i < SG_BYTES; i += 4)
        CHECK(pixels[i] == 255);

    printf(
        "SG_FRAME_OK id=%u bytes=%u\n",
        id, SG_BYTES
    );
}

static void system_graphics_suite(void) {
    CHECK(geteuid() == 0);

    CHECK(mkdir(
        "/tmp/repados-rust-sandbox", 0755
    ) == 0);

    int pair[2];

    CHECK(socketpair(
        AF_UNIX, SOCK_STREAM, 0, pair
    ) == 0);

    struct timeval timeout = {
        .tv_sec = 10,
        .tv_usec = 0
    };

    CHECK(setsockopt(
        pair[0], SOL_SOCKET, SO_RCVTIMEO,
        &timeout, sizeof(timeout)
    ) == 0);

    CHECK(setsockopt(
        pair[0], SOL_SOCKET, SO_SNDTIMEO,
        &timeout, sizeof(timeout)
    ) == 0);

    fflush(NULL);

    pid_t pid = fork();

    CHECK(pid >= 0);

    if (pid == 0) {
        close(pair[0]);

        if (dup2(pair[1], 0) < 0)
            _exit(120);

        if (dup2(pair[1], 1) < 0)
            _exit(121);

        if (pair[1] > 2)
            close(pair[1]);

        execl(
            "/usr/bin/repados-system",
            "repados-system",
            "--graphics-sandbox-v1",
            (char *)NULL
        );

        _exit(127);
    }

    close(pair[1]);

    puts("SG_CHILD_STARTED");

    const char *role =
        "org.repados.system/graphics/1";

    sg_expect(pair[0], 1, 1, role);

    puts("SG_SANDBOX_HANDSHAKE_OK");

    sg_send(
        pair[0], 2, 1, role, strlen(role)
    );

    sg_send(pair[0], 6, 1, NULL, 0);

    sg_expect(pair[0], 6, 1, "ready");

    puts("SG_RENDERER_READY");

    unsigned char *first = malloc(SG_BYTES);
    unsigned char *second = malloc(SG_BYTES);
    unsigned char *third = malloc(SG_BYTES);

    CHECK(first && second && third);

    sg_send(pair[0], 7, 2, NULL, 0);

    sg_frame(pair[0], 2, first);

    uint32_t tap[2] = {768, 1700};

    sg_send(pair[0], 7, 3, tap, sizeof(tap));

    sg_frame(pair[0], 3, second);

    sg_send(pair[0], 7, 4, tap, sizeof(tap));

    sg_frame(pair[0], 4, third);

    size_t pixel = (1640U * 1536U + 300U) * 4U;

    CHECK(memcmp(
        first + pixel, second + pixel, 4
    ) != 0);

    CHECK(memcmp(
        first + pixel, third + pixel, 4
    ) == 0);

    puts("SG_TOUCH_TOGGLE_OK");

    sg_send(pair[0], 5, 5, NULL, 0);

    sg_expect(pair[0], 5, 5, "");

    puts("SG_CLOSE_ACK_OK");

    close(pair[0]);

    free(first);
    free(second);
    free(third);

    int status;
    struct rusage usage;

    CHECK(wait4(pid, &status, 0, &usage) == pid);

    printf("SG_CHILD_STATUS=%d\n", status);

    CHECK(WIFEXITED(status));
    CHECK(WEXITSTATUS(status) == 0);

    printf(
        "SG_PEAK_RSS_KiB=%ld\n",
        usage.ru_maxrss
    );

    CHECK(rmdir(
        "/tmp/repados-rust-sandbox"
    ) == 0);

    CHECK(geteuid() == 0);

    errno = 0;

    CHECK(waitpid(-1, &status, WNOHANG) == -1);
    CHECK(errno == ECHILD);

    puts("SG_NO_ORPHAN_PROCESSES");
    puts("SG_SUPERVISOR_UNAFFECTED");
    puts("PHASE39D1D3_GRAPHICS_PASS");
}
