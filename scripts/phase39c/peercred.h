#ifndef REPADOS_PEERCRED_H
#define REPADOS_PEERCRED_H

#include <sys/socket.h>
#include <sys/un.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <sys/prctl.h>
#include <stddef.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>

#define IPC_DIR "/tmp/repados-ipc-security"
#define IPC_PATH IPC_DIR "/manager.sock"

static int peer_authorized(
    int fd,
    pid_t expected_pid,
    uid_t expected_uid,
    gid_t expected_gid
) {
    struct ucred peer;
    socklen_t size = sizeof(peer);

    if (getsockopt(
        fd, SOL_SOCKET, SO_PEERCRED,
        &peer, &size
    ) != 0)
        return 0;

    if (size != sizeof(peer))
        return 0;

    return peer.pid == expected_pid
        && peer.uid == expected_uid
        && peer.gid == expected_gid;
}

static struct sockaddr_un peer_address(void) {
    struct sockaddr_un address = {0};

    address.sun_family = AF_UNIX;

    memcpy(
        address.sun_path,
        IPC_PATH,
        sizeof(IPC_PATH)
    );

    return address;
}

static void peer_client(
    int listener,
    uid_t uid,
    gid_t gid
) {
    VERIFY(close(listener) == 0);

    VERIFY(setgroups(0, NULL) == 0);
    VERIFY(setresgid(gid, gid, gid) == 0);
    VERIFY(setresuid(uid, uid, uid) == 0);

    VERIFY(prctl(
        PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0
    ) == 0);

    int fd = socket(
        AF_UNIX,
        SOCK_STREAM | SOCK_CLOEXEC,
        0
    );

    VERIFY(fd >= 0);

    struct sockaddr_un address = peer_address();

    VERIFY(connect(
        fd,
        (struct sockaddr *)&address,
        sizeof(address)
    ) == 0);

    char response = 0;

    VERIFY(read(fd, &response, 1) == 1);

    if (uid == SANDBOX_UID) {
        VERIFY(response == 'Y');
    } else {
        VERIFY(response == 'N');
    }

    VERIFY(close(fd) == 0);

    _exit(0);
}

static void peer_test(
    int listener,
    uid_t uid,
    gid_t gid,
    int expected
) {
    fflush(NULL);

    pid_t pid = fork();

    CHECK(pid >= 0);

    if (pid == 0)
        peer_client(listener, uid, gid);

    int fd = accept4(
        listener, NULL, NULL,
        SOCK_CLOEXEC
    );

    CHECK(fd >= 0);

    int authorized = peer_authorized(
        fd, pid, SANDBOX_UID, SANDBOX_GID
    );

    CHECK(authorized == expected);

    CHECK(!peer_authorized(
        fd, pid + 1,
        SANDBOX_UID, SANDBOX_GID
    ));

    CHECK(!peer_authorized(
        fd, pid,
        SANDBOX_UID, SANDBOX_GID + 1
    ));

    char response = authorized ? 'Y' : 'N';

    CHECK(write(fd, &response, 1) == 1);
    CHECK(close(fd) == 0);

    int status;

    CHECK(waitpid(pid, &status, 0) == pid);
    CHECK(WIFEXITED(status));
    CHECK(WEXITSTATUS(status) == 0);

    if (authorized) {
        puts("IPC_AUTHORIZED_PEER_ACCEPTED");
    } else {
        puts("IPC_UNAUTHORIZED_PEER_DENIED");
    }
}

static void peercred_suite(void) {
    CHECK(geteuid() == 0);

    CHECK(mkdir(IPC_DIR, 0755) == 0);
    CHECK(chmod(IPC_DIR, 0755) == 0);

    int listener = socket(
        AF_UNIX,
        SOCK_STREAM | SOCK_CLOEXEC,
        0
    );

    CHECK(listener >= 0);

    struct sockaddr_un address = peer_address();

    CHECK(bind(
        listener,
        (struct sockaddr *)&address,
        sizeof(address)
    ) == 0);

    /*
     * Deliberately allow both test identities
     * to connect, so authorization is tested
     * independently of filesystem permissions.
     */
    CHECK(chmod(IPC_PATH, 0666) == 0);
    CHECK(listen(listener, 4) == 0);

    peer_test(
        listener,
        SANDBOX_UID,
        SANDBOX_GID,
        1
    );

    peer_test(
        listener,
        SANDBOX_UID + 1,
        SANDBOX_GID + 1,
        0
    );

    puts("IPC_WRONG_PID_DENIED");
    puts("IPC_WRONG_GID_DENIED");

    CHECK(close(listener) == 0);
    CHECK(unlink(IPC_PATH) == 0);
    CHECK(rmdir(IPC_DIR) == 0);

    /*
     * Verify the credential snapshot of a
     * socketpair created by the supervisor.
     */
    int pair[2];

    CHECK(socketpair(
        AF_UNIX,
        SOCK_STREAM | SOCK_CLOEXEC,
        0,
        pair
    ) == 0);

    CHECK(peer_authorized(
        pair[0], getpid(), 0, 0
    ));

    CHECK(!peer_authorized(
        pair[0], getpid(),
        SANDBOX_UID, SANDBOX_GID
    ));

    CHECK(close(pair[0]) == 0);
    CHECK(close(pair[1]) == 0);

    puts("IPC_SOCKETPAIR_CREDENTIAL_SNAPSHOT_OK");
    puts("IPC_CLEANUP_OK");
    puts("PHASE39C4A_PEERCRED_PASS");
}

#endif
