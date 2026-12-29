import gzip
import json
import hashlib
import os
import subprocess as sp
from pathlib import Path

import phase39c_integrated as base

ROOT = base.ROOT
os.chdir(ROOT)

OUT = ROOT / "build/phase39d-graphics-surface-guest"
OUT.mkdir(parents=True, exist_ok=True)

TARGET = "aarch64-unknown-linux-musl"

ENV = dict(
    os.environ,
    CARGO_NET_OFFLINE="true",
    CARGO_TARGET_DIR=str(
        ROOT / "build/phase39d-graphics-surface/cargo"
    ),
)

MANIFEST = (
    "system/repados-sandbox/Cargo.toml"
)

def build_artifact(arguments):
    command = [
        "cargo", "zigbuild",
        "--frozen",
        "--release",
        "--target", TARGET,
        "--manifest-path", MANIFEST,
        "--message-format=json-render-diagnostics",
    ] + arguments

    result = sp.run(
        command,
        env=ENV,
        stdout=sp.PIPE,
        check=True,
    )

    executables = []

    for line in result.stdout.splitlines():
        item = json.loads(line)

        if item.get("reason") != "compiler-artifact":
            continue

        executable = item.get("executable")

        if executable:
            executables.append(Path(executable))

    assert len(executables) == 1, executables

    path = executables[0]
    data = path.read_bytes()

    base.pc.arm64(data)

    print(
        "ARM64_ARTIFACT",
        path,
        len(data),
        hashlib.sha256(data).hexdigest(),
        flush=True,
    )

    return data

def prepare():
    tests = build_artifact(["--lib", "--tests"])

    probe = build_artifact([
        "--example", "kernel_probe"
    ])

    isolation = build_artifact([
        "--example", "isolation_probe"
    ])

    seccomp = build_artifact([
        "--example", "seccomp_probe"
    ])

    graphics = build_artifact([
        "--example", "graphics_seccomp_probe"
    ])

    surface_path = ROOT / (
        "build/phase39d-graphics-surface/cargo/"
        "aarch64-unknown-linux-musl/release/examples/"
        "graphics_surface_probe"
    )

    surface = surface_path.read_bytes()

    base.pc.arm64(surface)

    expected = (
        "707f0f933ceb384ac4e78cbf162fe5002f"
        "c56eadb0f684681e1747a1539867f2"
    )

    actual = hashlib.sha256(surface).hexdigest()

    assert actual == expected, actual

    print("GRAPHICS_SURFACE_ARTIFACT_VERIFIED", actual)

    source = (
        ROOT / "scripts/phase39c/init_integrated.c"
    ).read_text()

    anchor = "    adversarial_suite();"

    assert source.count(anchor) == 1

    extra = r'''
    puts("===== RUST SANDBOX UNIT TESTS =====");

    pid_t rust_pid = fork();
    CHECK(rust_pid >= 0);

    if (rust_pid == 0) {
        execl(
            "/sandbox-tests",
            "/sandbox-tests",
            "--test-threads=1",
            (char *)NULL
        );
        _exit(127);
    }

    int rust_status;

    CHECK(waitpid(
        rust_pid, &rust_status, 0
    ) == rust_pid);

    CHECK(WIFEXITED(rust_status));
    CHECK(WEXITSTATUS(rust_status) == 0);

    puts("RUST_SANDBOX_UNIT_TESTS_PASS");

    puts("===== RUST KERNEL BACKEND =====");

    rust_pid = fork();
    CHECK(rust_pid >= 0);

    if (rust_pid == 0) {
        execl(
            "/sandbox-kernel-probe",
            "/sandbox-kernel-probe",
            (char *)NULL
        );
        _exit(127);
    }

    CHECK(waitpid(
        rust_pid, &rust_status, 0
    ) == rust_pid);

    CHECK(WIFEXITED(rust_status));
    CHECK(WEXITSTATUS(rust_status) == 0);

    CHECK(geteuid() == 0);
    CHECK(getegid() == 0);

    CHECK(prctl(
        PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0
    ) == 0);

    CHECK(prctl(
        PR_GET_SECCOMP, 0, 0, 0, 0
    ) == 0);

    errno = 0;

    CHECK(waitpid(
        -1, &rust_status, WNOHANG
    ) == -1 && errno == ECHILD);

    puts("RUST_SUPERVISOR_UNAFFECTED");

    puts("PHASE39D1B2_KERNEL_PASS");

    CHECK(mkdir(
        "/tmp/repados-rust-sandbox", 0755
    ) == 0);

    fs_create_file(
        "/tmp/repados-rust-secret",
        "supervisor fixture"
    );

    rust_pid = fork();
    CHECK(rust_pid >= 0);

    if (rust_pid == 0) {
        execl(
            "/sandbox-isolation-probe",
            "/sandbox-isolation-probe",
            (char *)NULL
        );
        _exit(127);
    }

    CHECK(waitpid(
        rust_pid, &rust_status, 0
    ) == rust_pid);

    CHECK(WIFEXITED(rust_status));
    CHECK(WEXITSTATUS(rust_status) == 0);

    CHECK(geteuid() == 0);
    CHECK(access("/dev/null", F_OK) == 0);
    CHECK(access("/proc/self/status", F_OK) == 0);

    CHECK(access(
        "/tmp/repados-rust-secret", F_OK
    ) == 0);

    CHECK(access(
        "/tmp/repados-rust-sandbox/data", F_OK
    ) == -1);

    CHECK(errno == ENOENT);

    CHECK(rmdir(
        "/tmp/repados-rust-sandbox"
    ) == 0);

    CHECK(unlink(
        "/tmp/repados-rust-secret"
    ) == 0);

    errno = 0;
    CHECK(waitpid(
        -1, &rust_status, WNOHANG
    ) == -1 && errno == ECHILD);

    puts("RUST_ISOLATION_SUPERVISOR_OK");

    puts("PHASE39D1B3_ISOLATION_PASS");

    CHECK(mkdir(
        "/tmp/repados-rust-sandbox", 0755
    ) == 0);

    rust_pid = fork();
    CHECK(rust_pid >= 0);

    if (rust_pid == 0) {
        execl(
            "/sandbox-seccomp-probe",
            "/sandbox-seccomp-probe",
            (char *)NULL
        );
        _exit(127);
    }

    CHECK(waitpid(
        rust_pid, &rust_status, 0
    ) == rust_pid);

    CHECK(WIFEXITED(rust_status));
    CHECK(WEXITSTATUS(rust_status) == 0);

    CHECK(geteuid() == 0);

    CHECK(prctl(
        PR_GET_SECCOMP, 0, 0, 0, 0
    ) == 0);

    CHECK(rmdir(
        "/tmp/repados-rust-sandbox"
    ) == 0);

    errno = 0;
    CHECK(waitpid(
        -1, &rust_status, WNOHANG
    ) == -1 && errno == ECHILD);

    puts("RUST_SECCOMP_SUPERVISOR_OK");
    puts("PHASE39D1C_SECCOMP_PASS");

    CHECK(mkdir(
        "/tmp/repados-rust-sandbox", 0755
    ) == 0);

    rust_pid = fork();
    CHECK(rust_pid >= 0);

    if (rust_pid == 0) {
        execl(
            "/graphics-seccomp-probe",
            "/graphics-seccomp-probe",
            (char *)NULL
        );

        _exit(127);
    }

    CHECK(waitpid(
        rust_pid, &rust_status, 0
    ) == rust_pid);

    CHECK(WIFEXITED(rust_status));
    CHECK(WEXITSTATUS(rust_status) == 0);

    CHECK(geteuid() == 0);

    CHECK(prctl(
        PR_GET_SECCOMP, 0, 0, 0, 0
    ) == 0);

    CHECK(rmdir(
        "/tmp/repados-rust-sandbox"
    ) == 0);

    errno = 0;

    CHECK(waitpid(
        -1, &rust_status, WNOHANG
    ) == -1 && errno == ECHILD);

    puts("GRAPHICS_SUPERVISOR_UNAFFECTED");
    puts("GRAPHICS_NO_ORPHANS");
    puts("PHASE39D1D5C3C_GUEST_PASS");

    puts("===== RUST SURFACE UNDER SECCOMP =====");

    CHECK(mkdir(
        "/tmp/repados-rust-sandbox", 0755
    ) == 0);

    rust_pid = fork();

    CHECK(rust_pid >= 0);

    if (rust_pid == 0) {
        execl(
            "/graphics-surface-probe",
            "/graphics-surface-probe",
            (char *)NULL
        );

        _exit(127);
    }

    CHECK(waitpid(
        rust_pid, &rust_status, 0
    ) == rust_pid);

    printf(
        "GRAPHICS_SURFACE_CHILD_STATUS %d\n",
        rust_status
    );

    CHECK(WIFEXITED(rust_status));
    CHECK(WEXITSTATUS(rust_status) == 0);

    CHECK(geteuid() == 0);
    CHECK(getegid() == 0);

    CHECK(prctl(
        PR_GET_SECCOMP, 0, 0, 0, 0
    ) == 0);

    CHECK(rmdir(
        "/tmp/repados-rust-sandbox"
    ) == 0);

    errno = 0;

    CHECK(waitpid(
        -1, &rust_status, WNOHANG
    ) == -1 && errno == ECHILD);

    puts("GRAPHICS_SURFACE_SUPERVISOR_OK");
    puts("GRAPHICS_SURFACE_NO_ORPHANS");
    puts("PHASE39D1D5C4C2_GUEST_PASS");


'''

    source = source.replace(
        anchor,
        anchor + "\n" + extra,
        1,
    )

    init_source = OUT / "init.c"
    init_source.write_text(source)

    init = OUT / "init"

    sp.run([
        "zig", "cc",
        "-target", "aarch64-linux-musl",
        "-static", "-Os", "-Wall", "-Werror",
        "-I", str(ROOT / "scripts/phase39c"),
        str(init_source),
        "-o", str(init),
    ], env=ENV, check=True)

    files = {
        "init": init.read_bytes(),
        "sandbox-tests": tests,
        "sandbox-kernel-probe": probe,
        "sandbox-isolation-probe": isolation,
        "sandbox-seccomp-probe": seccomp,
        "graphics-seccomp-probe": graphics,
        "graphics-surface-probe": surface,
    }

    directories = [
        "proc", "sys", "dev",
        "tmp", "bin", "usr", "usr/bin",
    ]

    chunks = [
        base.pc.entry(directory, b"", 0o040755)
        for directory in directories
    ]

    for name, data in sorted(files.items()):
        chunks.append(
            base.pc.entry(name, data, 0o100755)
        )

    raw = (
        b"".join(chunks)
        + base.pc.entry("TRAILER!!!")
    )

    base.pc.unpack(raw)

    image = gzip.compress(
        raw,
        compresslevel=2,
        mtime=0,
    )

    path = OUT / "sandbox-kernel.gz"
    path.write_bytes(image)

    print("INITRAMFS_OK", path, len(image))

    return path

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
        "console=ttyAMA0 rdinit=/init "
        "panic=1 loglevel=4 random.trust_cpu=on",
    ]

    result = sp.run(
        command,
        stdin=sp.DEVNULL,
        stdout=sp.PIPE,
        stderr=sp.STDOUT,
        timeout=240,
    )

    output = result.stdout.decode(
        errors="replace"
    )

    output = output.replace("\r\n", "\n")
    output = output.replace("\r", "\n")

    print(output, flush=True)

    result.check_returncode()

    markers = [
        "PHASE39C6_ADVERSARIAL_PASS",
        "RUST_SANDBOX_UNIT_TESTS_PASS",
        "RUST_SANDBOX_KERNEL_PASS",
        "RUST_SUPERVISOR_UNAFFECTED",
        "PHASE39D1B2_KERNEL_PASS",
        "RUST_ISOLATION_PASS",
        "RUST_ISOLATION_SUPERVISOR_OK",
        "PHASE39D1B3_ISOLATION_PASS",
        "RUST_SECCOMP_PASS",
        "RUST_SECCOMP_SUPERVISOR_OK",
        "PHASE39D1C_SECCOMP_PASS",
        "PHASE39B_PASS",
        "GRAPHICS_FILTER_ACTIVE",
        "GRAPHICS_DENIED CLOSE_GRAPHICS_DESCRIPTOR",
        "GRAPHICS_DENIED CLOSE_GRAPHICS_DESCRIPTOR_HIGH_BITS",
        "GRAPHICS_DESCRIPTOR_STABLE",
        "GRAPHICS_WRITE_GROWTH_DENIED",
        "GRAPHICS_FILE_SIZE_PRESERVED",
        "GRAPHICS_MEMFD_OK",
        "GRAPHICS_RETINA_SIZE_OK",
        "GRAPHICS_PIXEL_WRITE_OK",
        "GRAPHICS_SEALS_OK",
        "GRAPHICS_METADATA_OK",
        "GRAPHICS_READ_MAPPING_OK",
        "GRAPHICS_DENIED MEMFD_FLAGS",
        "GRAPHICS_DENIED SURFACE_SIZE",
        "GRAPHICS_DENIED INCOMPLETE_SEALS",
        "GRAPHICS_DENIED DUPLICATE_DESCRIPTOR",
        "GRAPHICS_DENIED EXECUTABLE_MMAP",
        "GRAPHICS_DENIED EXECUTABLE_MPROTECT",
        "GRAPHICS_DENIED NETWORK",
        "GRAPHICS_DENIED NEW_UNIX_SOCKET",
        "GRAPHICS_DENIED FILESYSTEM",
        "GRAPHICS_DENIED RECEIVE_DESCRIPTOR",
        "GRAPHICS_DENIED WRONG_GRAPHICS_CHANNEL",
        "GRAPHICS_DENIED WRONG_SEND_FLAGS",
        "GRAPHICS_DENIED POLICY_CHANGE",
        "GRAPHICS_SECCOMP_PROBE_PASS",
        "GRAPHICS_SUPERVISOR_UNAFFECTED",
        "GRAPHICS_NO_ORPHANS",
        "PHASE39D1D5C3C_GUEST_PASS",
        "RUST_GRAPHICS_SURFACE_PLAN_OK",
        "RUST_GRAPHICS_SURFACE_SANDBOX_ACTIVE",
        "RUST_GRAPHICS_PIXELS_READY",
        "RUST_GRAPHICS_SURFACE_CREATED",
        "RUST_GRAPHICS_SURFACE_VERIFIED",
        "RUST_GRAPHICS_FIVE_SEALS_OK",
        "RUST_GRAPHICS_PIXEL_INTEGRITY_OK bytes=12582912",
        "RUST_GRAPHICS_SURFACE_RELEASED",
        "RUST_GRAPHICS_SURFACE_PROBE_PASS",
        "GRAPHICS_SURFACE_CHILD_STATUS 0",
        "GRAPHICS_SURFACE_SUPERVISOR_OK",
        "GRAPHICS_SURFACE_NO_ORPHANS",
        "PHASE39D1D5C4C2_GUEST_PASS",
    ]

    for marker in markers:
        assert marker in output.splitlines(), marker

    print("ALL_REQUIRED_MARKERS_OK")

if __name__ == "__main__":
    base.verify()

    try:
        image = prepare()
        boot(image)
    finally:
        base.verify()

    print("PHASE39D1D5C4C2_VALIDATION_PASS")
    print("NO_DEVICE_COMMANDS_EXECUTED")
