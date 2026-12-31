// Fixed diskless guest entry point. Never run on the development host.
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/sysinfo.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include <unistd.h>
#define ROOT "/sys/fs/cgroup"
#define CHECK(condition) do { if (!(condition)) { \
    fprintf(stderr,"RESOURCE_FAIL line=%d errno=%d %s\n", __LINE__,errno,#condition); \
    reboot(RB_POWER_OFF); _exit(1); } } while(0)

static void run(const char *file, const char *arg) {
    printf("RUN %s %s\n",file,arg?arg:"");
    pid_t pid=fork();
    CHECK(pid>=0);
    if(!pid){
        execl(file,file,arg,(char *)NULL);
        perror(file);
        _exit(127);
    }
    int status;
    struct rusage u;
    CHECK(wait4(pid,&status,0,&u)==pid);
    printf("EXIT file=%s pid=%d status=%d rss_KiB=%ld user_us=%ld sys_us=%ld voluntary=%ld involuntary=%ld\n",
           file,pid,status,u.ru_maxrss,u.ru_utime.tv_sec*1000000+u.ru_utime.tv_usec,
           u.ru_stime.tv_sec*1000000+u.ru_stime.tv_usec,u.ru_nvcsw,u.ru_nivcsw);
    CHECK(WIFEXITED(status) && WEXITSTATUS(status)==0);
    CHECK(waitpid(-1,NULL,WNOHANG)==-1 && errno==ECHILD);
}

int main(void) {
    if(getpid()!=1) return 125;
    setbuf(stdout,NULL);
    struct utsname u;
    struct sysinfo info;
    CHECK(!uname(&u) && !sysinfo(&info));
    printf("GUEST %s %s CPUs=%ld RAM_KiB=%lu\n",u.machine,u.release,
           sysconf(_SC_NPROCESSORS_ONLN),info.totalram*info.mem_unit/1024);
    CHECK(!strcmp(u.machine,"aarch64") && sysconf(_SC_NPROCESSORS_ONLN)==3);
    CHECK(!mount("proc","/proc","proc",0,NULL));
    CHECK(!mount("sysfs","/sys","sysfs",0,NULL));
    CHECK(!mount("devtmpfs","/dev","devtmpfs",0,NULL));
    CHECK(!mount("tmpfs","/tmp","tmpfs",MS_NODEV|MS_NOSUID,"size=64m"));
    CHECK(!mkdir("/tmp/repados-rust-sandbox",0755));
    CHECK(!mount("cgroup2",ROOT,"cgroup2",0,NULL));
    run("/resource-validation","unsupported");
    int fd=open(ROOT "/cgroup.subtree_control",O_WRONLY|O_CLOEXEC);
    const char command[]="+memory +pids";
    CHECK(fd>=0 && write(fd,command,sizeof(command)-1)==sizeof(command)-1);
    CHECK(!close(fd));
    run("/app-manager","process::guest::tests::");
    run("/memory","--test-threads=1");
    run("/surface-linux","--test-threads=1");
    run("/budgeted-surface","--test-threads=1");
    run("/sandbox","--test-threads=1");
    run("/resource-validation",NULL);
    run("/graphics-resource-supervisor","--stress-long");
    run("/graphics-resource-supervisor","--idle");
    run("/graphics-resource-supervisor","--worker");
    run("/graphics-resource-supervisor","--process");
    run("/graphics-resource-supervisor","--cgroup");
    run("/graphics-resource-supervisor","--native");
    run("/graphics-resource-supervisor","--guard");
    run("/graphics-resource-supervisor","--managed");

    run("/graphics-resource-supervisor","--healthy-long");
    run("/graphics-resource-supervisor","--duplicate-long");
    if(access("/graphics-cgroup-supervisor",X_OK)==0)
        run("/graphics-cgroup-supervisor",NULL);
    DIR *root=opendir(ROOT);
    CHECK(root);
    struct dirent *entry;
    while((entry=readdir(root))) CHECK(strncmp(entry->d_name,"repados-",8)!=0);
    CHECK(!closedir(root));
    CHECK(!umount(ROOT));
    puts("RESOURCE_GUEST_CLEAN groups_removed children_reaped");
    reboot(RB_POWER_OFF);
    return 1;
}
