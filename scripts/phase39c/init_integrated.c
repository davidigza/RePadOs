#define _GNU_SOURCE
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/utsname.h>
#include <unistd.h>
#include <sys/sysinfo.h>
#include <sys/statvfs.h>
#include <sys/prctl.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <fcntl.h>

static void finish(int ok) {
    puts(ok ? "PHASE39B_PASS" : "PHASE39B_FAIL");
    fflush(NULL);
    reboot(RB_POWER_OFF);
    _exit(1);
}
#define CHECK(x) do { if (!(x)) {fprintf(stderr,"FAIL line=%d %s errno=%d\n",__LINE__,#x,errno);finish(0);} } while(0)
static void suite(void);
#include <time.h>
#include "identity.h"
#include "seccomp.h"
#include "filesystem.h"
#include "peercred.h"
#include "descriptors.h"
#include "graphics_memory.h"
#include "resources.h"
#include "adversarial.h"
int main(int argc, char **argv) {
    if (getpid()!=1) {
        const char *name=strrchr(argv[0],'/');
        if (!name) return 2;
        if (!strcmp(name,"/sleep") && argc==2) return sleep(atoi(argv[1]))!=0;
        if (!strcmp(name,"/true")) return 0;
        return 1;
    }
    setbuf(stdout,NULL);
    CHECK(!mount("proc","/proc","proc",0,NULL));
    CHECK(!mount("sysfs","/sys","sysfs",MS_RDONLY,NULL));
    CHECK(!mount("devtmpfs","/dev","devtmpfs",0,NULL));
    CHECK(!mount("tmpfs","/tmp","tmpfs",MS_NOSUID|MS_NODEV,"size=256m"));
    struct utsname u;
    struct sysinfo info;
    CHECK(!uname(&u) && !sysinfo(&info));
    printf("guest=%s arch=%s release=%s cpus=%ld RAM_KiB=%lu page=%ld pid=%d\n",
           u.sysname,u.machine,u.release,sysconf(_SC_NPROCESSORS_ONLN),
           info.totalram*info.mem_unit/1024,sysconf(_SC_PAGESIZE),getpid());
    CHECK(!strcmp(u.machine,"aarch64") && !strncmp(u.release,"6.18.71",7));
    CHECK(sysconf(_SC_NPROCESSORS_ONLN)==3 && info.totalram*info.mem_unit>1800UL*1024*1024);
    int pair[2], fd=memfd_create("probe",MFD_CLOEXEC|MFD_ALLOW_SEALING);
    CHECK(fd>=0 && !socketpair(AF_UNIX,SOCK_STREAM,0,pair));
    CHECK(prctl(PR_GET_SECCOMP,0,0,0,0)>=0);
    close(pair[0]); close(pair[1]); close(fd);
    puts("CAPABILITIES_OK memfd unix_socketpair seccomp proc sysfs_ro tmpfs");
    identity_suite();
    seccomp_suite();
    filesystem_suite();
    peercred_suite();
    descriptors_suite();
    graphics_memory_suite();
    resources_suite();
    adversarial_suite();
    if (access("/suite", F_OK) == 0) {
        suite();
        puts("PHASE39C7_INTEGRATED_PASS");
    }
    finish(1);
}
static void suite(void) __attribute__((unused));
#include "../phase39b/suite.h"
