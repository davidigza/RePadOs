import gzip
import hashlib
import re
import subprocess as sp
from pathlib import Path

import phase39c_integrated as base

ROOT = Path(__file__).resolve().parents[1]

OUT = ROOT / "build/phase39d-deadline-guest"

OUT.mkdir(parents=True, exist_ok=True)

TEST = (
    ROOT
    / "build/phase39d-deadline/cargo"
    / "aarch64-unknown-linux-musl/release/build"
    / "repados-sandbox/077b1517ae5affa2/out"
    / "repados_sandbox-077b1517ae5affa2"
)

EXPECTED = (
    "4d41f441393ffdf2972c11f23945a22746"
    "3efd4e4354c12e7bf09e33febf8bca"
)

def verify():
    base.verify()

    data = TEST.read_bytes()

    base.pc.arm64(data)

    actual = hashlib.sha256(data).hexdigest()

    assert actual == EXPECTED, (
        "Unexpected test artifact",
        actual,
    )

    print("DEADLINE_TEST_PIN_OK", actual)

    return data


def prepare():
    source = OUT / "init.c"

    source.write_text(r'''
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <errno.h>
#include <sys/mount.h>
#include <sys/wait.h>
#include <sys/reboot.h>

static void finish(int ok)
{
    puts(ok
        ? "PHASE39D1D5C4E4C4E4B_GUEST_PASS"
        : "PHASE39D1D5C4E4C4E4B_GUEST_FAIL");

    fflush(NULL);
    sync();

    reboot(RB_POWER_OFF);

    for (;;) pause();
}

int main(void)
{
    setvbuf(stdout, NULL, _IONBF, 0);
    setvbuf(stderr, NULL, _IONBF, 0);

    if (getpid() != 1) finish(0);

    if (mount("proc", "/proc", "proc",
              MS_NOSUID | MS_NODEV | MS_NOEXEC,
              NULL) != 0) {
        perror("mount proc");
        finish(0);
    }

    if (mount("devtmpfs", "/dev", "devtmpfs",
              MS_NOSUID, NULL) != 0) {
        perror("mount devtmpfs");
        finish(0);
    }

    if (mount("tmpfs", "/tmp", "tmpfs",
              MS_NOSUID | MS_NODEV,
              "size=16m,mode=1777") != 0) {
        perror("mount tmpfs");
        finish(0);
    }

    if (access("/bin/sleep", X_OK) != 0) {
        perror("Missing executable /bin/sleep");
        finish(0);
    }

    if (access("/dev/null", R_OK | W_OK) != 0) {
        perror("Missing /dev/null");
        finish(0);
    }

    puts("DEADLINE_SLEEP_EXECUTABLE_VERIFIED");
    puts("DEADLINE_DEV_NULL_VERIFIED");
    puts("DEADLINE_ARM64_GUEST_READY");

    pid_t pid = fork();

    if (pid < 0) finish(0);

    if (pid == 0) {
        execl(
            "/deadline-tests",
            "deadline-tests",
            "--test-threads=1",
            "--nocapture",
            (char *)NULL
        );

        perror("exec tests");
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

    puts("DEADLINE_TEST_PROCESS_EXIT_OK");

    errno = 0;

    result = waitpid(-1, &status, WNOHANG);

    if (result != -1 || errno != ECHILD) {
        puts("UNEXPECTED_CHILD_PROCESS");
        finish(0);
    }

    puts("DEADLINE_NO_ORPHANS");

    finish(1);

    return 0;
}
''')

    init = OUT / "init"

    sp.run([
        "zig", "cc",
        "-target", "aarch64-linux-musl",
        "-static",
        "-Os",
        "-Wall",
        "-Werror",
        str(source),
        "-o", str(init),
    ], check=True)

    base.pc.arm64(init.read_bytes())

    sleeper = OUT / "sleep"

    sp.run([
        "zig", "cc",
        "-target", "aarch64-linux-musl",
        "-static",
        "-Os",
        "-Wall",
        "-Werror",
        str(ROOT / "scripts/phase39d/child_guard_sleep.c"),
        "-o", str(sleeper),
    ], check=True)

    sleeper_data = sleeper.read_bytes()

    base.pc.arm64(sleeper_data)

    print(
        "DEADLINE_SLEEP_FIXTURE_OK",
        hashlib.sha256(sleeper_data).hexdigest(),
    )

    entries = [
        ("bin", 0o040755, b""),
        ("bin/sleep", 0o100755, sleeper_data),
        ("proc", 0o040755, b""),
        ("dev", 0o040755, b""),
        ("tmp", 0o041777, b""),
        ("init", 0o100755, init.read_bytes()),
        ("deadline-tests", 0o100755, verify()),
        ("TRAILER!!!", 0, b""),
    ]

    archive = bytearray()

    for inode, (name, mode, payload) in enumerate(
        entries, 1
    ):
        filename = name.encode() + b"\0"

        fields = [
            inode, mode, 0, 0, 1, 0,
            len(payload),
            0, 0, 0, 0,
            len(filename), 0,
        ]

        archive.extend(
            b"070701"
            + "".join(
                f"{value:08x}" for value in fields
            ).encode()
        )

        archive.extend(filename)
        archive.extend(b"\0" * (-len(archive) % 4))

        archive.extend(payload)
        archive.extend(b"\0" * (-len(archive) % 4))

    image = OUT / "initramfs.cpio.gz"

    image.write_bytes(
        gzip.compress(
            bytes(archive),
            compresslevel=2,
            mtime=0,
        )
    )

    print("DEADLINE_INITRAMFS_OK", image)

    return image


def boot(image):
    command = [
        str(base.Q),
        "-nodefaults",
        "-no-user-config",
        "-no-reboot",
        "-display", "none",
        "-monitor", "none",
        "-serial", "stdio",
        "-nic", "none",
        "-machine", "virt-11.0",
        "-accel", "hvf",
        "-cpu", "host",
        "-smp", "3",
        "-m", "2048",
        "-kernel", str(base.K),
        "-initrd", str(image),
        "-append",
        "console=ttyAMA0 rdinit=/init panic=1 loglevel=4",
    ]

    print("HVF_ONLY ARM64 2048 MiB 3 vCPU")

    result = sp.run(
        command,
        stdout=sp.PIPE,
        stderr=sp.STDOUT,
        text=True,
        timeout=120,
    )

    output = result.stdout

    print(output, flush=True)

    assert result.returncode == 0

    lines = output.splitlines()

    for marker in [
        "DEADLINE_SLEEP_EXECUTABLE_VERIFIED",
        "DEADLINE_DEV_NULL_VERIFIED",
        "DEADLINE_ARM64_GUEST_READY",
        "PANIC_UNWIND_CHILD_REAPED",
        "DEADLINE_TEST_PROCESS_EXIT_OK",
        "DEADLINE_NO_ORPHANS",
        "PHASE39D1D5C4E4C4E4B_GUEST_PASS",
    ]:
        assert marker in lines, marker

    assert "GUEST_FAIL" not in output
    assert "Kernel panic" not in output

    summary = re.search(
        r"test result: ok\. (\d+) passed; "
        r"0 failed; 0 ignored; 0 measured; "
        r"0 filtered out",
        output,
    )

    assert summary is not None

    assert int(summary.group(1)) == 26, (
        "Unexpected test count",
        summary.group(1),
    )

    deadline_tests = [
        "copied_deadline_does_not_reset_budget",
        "exact_boundary_is_expired",
        "deadline_overflow_is_rejected",
        "expired_budget_cannot_be_reused",
        "fractional_millisecond_rounds_up",
        "large_poll_timeout_is_clamped",
        "expired_poll_returns_timeout",
        "operations_share_one_budget",
        "positive_budget_is_available",
        "submillisecond_timeout_rounds_up",
        "zero_budget_expires_immediately",
    ]

    for name in deadline_tests:
        assert re.search(
            rf"test deadline::tests::{name} \.\.\. ok",
            output,
        ), name

    child_tests = [
        "reaps_running_child",
        "cleanup_is_idempotent",
        "handles_already_exited_child",
        "drop_reaps_child",
        "panic_unwinding_reaps_child",
    ]

    for name in child_tests:
        pattern = (
            rf"test child_guard::tests::{name}"
            r" \.\.\. .*?\bok\b"
        )

        assert re.search(
            pattern, output, re.DOTALL
        ), name

    print("DEADLINE_ARM64_TESTS_OK total=11")
    print("CHILD_GUARD_ARM64_TESTS_OK total=5")
    print("SANDBOX_REGRESSION_OK total=10")
    print("ALL_ARM64_TESTS_OK total=26")


verify()

try:
    image = prepare()
    boot(image)
finally:
    verify()

print("PHASE39D1D5C4E4C4E4B_VALIDATION_PASS")
print("NO_DEVICE_COMMANDS_EXECUTED")
