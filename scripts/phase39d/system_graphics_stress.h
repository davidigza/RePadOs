// Compiled only into the diskless test guest. No real device paths.
#include <sys/wait.h>
#include <sys/resource.h>
#include <time.h>
#include <signal.h>
#include <dirent.h>
#include <stdint.h>
#include <sys/stat.h>
#define FRAME (1536u*2048*4)
#define SYSTEM "/usr/bin/repados-system"
#define POWER "/usr/bin/repados-power"
#define UI "/usr/bin/repados-ui"
static long micros(void) {
    struct timespec t;
    CHECK(clock_gettime(CLOCK_MONOTONIC,&t)==0);
    return t.tv_sec*1000000+t.tv_nsec/1000;
}
static long usec(struct timeval t) { return t.tv_sec*1000000+t.tv_usec; }
static long peak, cpu;
static void reap(pid_t pid, const char *name, long start, int sig) {
    int status;
    struct rusage r;
    CHECK(wait4(pid,&status,0,&r)==pid);
    long elapsed=micros()-start;
    long spent=usec(r.ru_utime)+usec(r.ru_stime);
    if(name) printf("usage %s wall_us=%ld cpu_us=%ld maxrss_KiB=%ld status=%d\n",
                    name,elapsed,spent,r.ru_maxrss,status);
    if (sig) CHECK(WIFSIGNALED(status) && WTERMSIG(status)==sig);
    else CHECK(WIFEXITED(status) && WEXITSTATUS(status)==0);
    if (peak<r.ru_maxrss) peak=r.ru_maxrss;
    cpu+=spent;
}
static void __attribute__((unused)) run(char *const args[]) {
    printf("RUN %s %s\n",args[0],args[1]);
    long start=micros();
    pid_t pid=fork();
    CHECK(pid>=0);
    if(pid==0) {
        execv(args[0],args);
        perror(args[0]); _exit(127);
    }
    reap(pid,args[0],start,0);
}
static void transfer(int fd, void *data, size_t size, int sending) {
    unsigned char *p=data;
    while(size) {
        ssize_t n=sending?write(fd,p,size):read(fd,p,size);
        if(n<0 && errno==EINTR) continue;
        CHECK(n>0);
        size-=n;
        p+=n;
    }
}
// Linux arm64 little-endian RPAD v1, fixed expected frame sizes.
static void packet(int fd,int sending,unsigned kind,unsigned seq,const void *payload,size_t len) {
    uint32_t header[]={0x44415052,1|(kind<<16),seq,len};
    unsigned char data[80];
    CHECK(16+len<=sizeof data);
    memcpy(data,header,16);
    if(len) memcpy(data+16,payload,len);
    if(sending) transfer(fd,data,16+len,1);
    else {
        unsigned char received[80];
        transfer(fd,received,16+len,0);
        CHECK(!memcmp(received,data,16+len));
    }
}
#define MSG(fd,send,k,id,str) packet(fd,send,k,id,str,sizeof(str)-1)

static int descriptors(void) {
    DIR *d=opendir("/proc/self/fd");
    CHECK(d);
    int count=0;
    while(readdir(d)) count++;
    closedir(d);
    return count-3;
}

// Boundary test: only the producer has a writable mapping. Seal before
// passing ownership, then require a fresh read-only mapping in the consumer.
static void sealed_frame(unsigned char *pixels) {
    int fd=memfd_create("retina",MFD_CLOEXEC|MFD_ALLOW_SEALING);
    CHECK(fd>=0 && !ftruncate(fd,FRAME));
    int channel[2];
    CHECK(!socketpair(AF_UNIX,SOCK_STREAM|SOCK_CLOEXEC,0,channel));
    long start=micros();
    pid_t pid=fork();
    CHECK(pid>=0);
    int seals=F_SEAL_WRITE|F_SEAL_GROW|F_SEAL_SHRINK|F_SEAL_SEAL;
    if(!pid) {
        close(channel[0]);
        void *w=mmap(NULL,FRAME,PROT_WRITE|PROT_READ,MAP_SHARED,fd,0);
        if(w==MAP_FAILED) _exit(10);
        memcpy(w,pixels,FRAME);
        if(fcntl(fd,F_ADD_SEALS,F_SEAL_WRITE)!=-1 || errno!=EBUSY) _exit(11);
        if(munmap(w,FRAME) || fcntl(fd,F_ADD_SEALS,seals)) _exit(12);
        if(write(channel[1],"R",1)!=1) _exit(13);
        char ack;
        if(read(channel[1],&ack,1)!=1 || ack!='A') _exit(14);
        _exit(0);
    }
    close(channel[1]);
    char ready;
    CHECK(read(channel[0],&ready,1)==1 && ready=='R');
    CHECK(fcntl(fd,F_GET_SEALS)==seals);
    struct stat s;
    CHECK(!fstat(fd,&s) && s.st_size==FRAME);
    CHECK(ftruncate(fd,0)<0 && errno==EPERM);
    CHECK(ftruncate(fd,FRAME+1)<0 && errno==EPERM);
    CHECK(pwrite(fd,"!",1,0)<0 && errno==EPERM);
    CHECK(mmap(NULL,FRAME,PROT_WRITE,MAP_SHARED,fd,0)==MAP_FAILED && errno==EPERM);
    void *r=mmap(NULL,FRAME,PROT_READ,MAP_SHARED,fd,0);
    CHECK(r!=MAP_FAILED && !memcmp(r,pixels,FRAME));
    CHECK(!munmap(r,FRAME));
    CHECK(write(channel[0],"A",1)==1);
    reap(pid,"memfd-producer",start,0);
    close(channel[0]); close(fd);
    puts("MEMFD_OK 12582912 bytes equal, READY/ACK, writable mapping blocked seals, mutation denied");
}
static int compare_long(const void *a,const void *b) {
    long x=*(const long*)a,y=*(const long*)b;
    return (x>y)-(x<y);
}
static void stats(const char *name,long *samples,int n) {
    qsort(samples,n,sizeof(long),compare_long);
    printf("%s n=%d p50_us=%ld p95_us=%ld max_us=%ld\n",name,n,samples[(n-1)/2],
           samples[(n*95+99)/100-1],samples[n-1]);
}

static void verify_system_security(pid_t pid) {
    char path[256];
    char line[1024];

    snprintf(
        path, sizeof(path),
        "/proc/%d/status", (int)pid
    );

    FILE *f = fopen(path, "r");
    CHECK(f);

    unsigned mask = 0;

    while (fgets(line, sizeof(line), f)) {
        unsigned a, b, c, d;
        unsigned long long caps;

        if (sscanf(
            line, "Uid: %u %u %u %u",
            &a, &b, &c, &d
        ) == 4) {
            CHECK(a == 20001 && b == 20001);
            CHECK(c == 20001 && d == 20001);
            mask |= 1u << 0;
            printf("SEC %s", line);
        }

        if (sscanf(
            line, "Gid: %u %u %u %u",
            &a, &b, &c, &d
        ) == 4) {
            CHECK(a == 20001 && b == 20001);
            CHECK(c == 20001 && d == 20001);
            mask |= 1u << 1;
            printf("SEC %s", line);
        }

        if (!strncmp(line, "Groups:", 7)) {
            CHECK(
                line[7 + strspn(
                    line + 7, " \t\r\n"
                )] == '\0'
            );
            mask |= 1u << 2;
            printf("SEC %s", line);
        }

        if (sscanf(
            line, "NoNewPrivs: %u", &a
        ) == 1) {
            CHECK(a == 1);
            mask |= 1u << 3;
            printf("SEC %s", line);
        }

        if (sscanf(
            line, "Seccomp: %u", &a
        ) == 1) {
            CHECK(a == 2);
            mask |= 1u << 4;
            printf("SEC %s", line);
        }

        if (sscanf(
            line, "CapEff: %llx", &caps
        ) == 1) {
            CHECK(caps == 0);
            mask |= 1u << 5;
            printf("SEC %s", line);
        }

        if (sscanf(
            line, "CapPrm: %llx", &caps
        ) == 1) {
            CHECK(caps == 0);
            mask |= 1u << 6;
            printf("SEC %s", line);
        }

        if (sscanf(
            line, "CapInh: %llx", &caps
        ) == 1) {
            CHECK(caps == 0);
            mask |= 1u << 7;
            printf("SEC %s", line);
        }

        if (sscanf(
            line, "CapAmb: %llx", &caps
        ) == 1) {
            CHECK(caps == 0);
            mask |= 1u << 8;
            printf("SEC %s", line);
        }

        if (sscanf(
            line, "CapBnd: %llx", &caps
        ) == 1) {
            CHECK(caps == 0);
            mask |= 1u << 9;
            printf("SEC %s", line);
        }
    }

    fclose(f);

    CHECK(mask == 1023u);

    puts("SG_SECURITY_STATUS_OK");

    struct rlimit limit;

    CHECK(!prlimit(pid, RLIMIT_AS, NULL, &limit));
    CHECK(limit.rlim_cur == 256UL * 1024 * 1024);
    CHECK(limit.rlim_max == limit.rlim_cur);

    CHECK(!prlimit(pid, RLIMIT_NOFILE, NULL, &limit));
    CHECK(limit.rlim_cur == 32);
    CHECK(limit.rlim_max == 32);

    CHECK(!prlimit(pid, RLIMIT_NPROC, NULL, &limit));
    CHECK(limit.rlim_cur == 8);
    CHECK(limit.rlim_max == 8);

    CHECK(!prlimit(pid, RLIMIT_CPU, NULL, &limit));
    CHECK(limit.rlim_cur == 120);
    CHECK(limit.rlim_max == 120);

    CHECK(!prlimit(pid, RLIMIT_CORE, NULL, &limit));
    CHECK(limit.rlim_cur == 0);
    CHECK(limit.rlim_max == 0);

    puts("SG_SECURITY_LIMITS_OK");

    snprintf(
        path, sizeof(path),
        "/proc/%d/fd", (int)pid
    );

    DIR *dir = opendir(path);
    CHECK(dir);

    unsigned fd_mask = 0;
    struct dirent *entry;

    while ((entry = readdir(dir))) {
        if (entry->d_name[0] == '.')
            continue;

        char *end;
        long fd = strtol(entry->d_name, &end, 10);

        CHECK(*end == '\0');
        CHECK(fd >= 0 && fd <= 2);

        fd_mask |= 1u << fd;
    }

    closedir(dir);

    CHECK(fd_mask == 7u);

    puts("SG_SECURITY_DESCRIPTORS_OK");

    snprintf(
        path, sizeof(path),
        "/proc/%d/ns/mnt", (int)pid
    );

    struct stat child_ns, parent_ns;

    CHECK(!stat(path, &child_ns));
    CHECK(!stat("/proc/self/ns/mnt", &parent_ns));

    CHECK(
        child_ns.st_ino != parent_ns.st_ino
        || child_ns.st_dev != parent_ns.st_dev
    );

    puts("SG_SECURITY_NAMESPACE_OK");
}

static void graphics(void) {
    enum {N=100};
    unsigned char *rgba=malloc(FRAME);
    CHECK(rgba);
    long ready[N],frame[N*3],stop[N],cycle[N];
    int count=descriptors();
    peak=cpu=0;
    for(int i=0;i<N;i++) {
        int fds[2];
        CHECK(!socketpair(AF_UNIX,SOCK_STREAM|SOCK_CLOEXEC,0,fds));
        long t=micros();
        pid_t pid=fork();
        CHECK(pid>=0);
        if(!pid) {
            if(dup2(fds[1],0)<0 || dup2(fds[1],1)<0) _exit(126);
            execl(SYSTEM,SYSTEM,"--graphics-sandbox-v1",(char *)NULL);
            _exit(127);
        }

        close(fds[1]);

        struct timeval timeout = {
            .tv_sec = 10,
            .tv_usec = 0
        };

        CHECK(!setsockopt(
            fds[0], SOL_SOCKET, SO_RCVTIMEO,
            &timeout, sizeof(timeout)
        ));

        CHECK(!setsockopt(
            fds[0], SOL_SOCKET, SO_SNDTIMEO,
            &timeout, sizeof(timeout)
        ));

        puts("SG_CHILD_STARTED");

        int fd=fds[0];
        MSG(fd,0,1,1,"org.repados.system/graphics/1");
        MSG(fd,1,2,1,"org.repados.system/graphics/1");
        MSG(fd,1,6,1,"");
        MSG(fd,0,6,1,"ready");

        ready[i]=micros()-t;
        puts("SG_RENDERER_READY");
        verify_system_security(pid);
        for(int j=0;j<3;j++) {
            uint32_t tap[]={768,1700};
            long draw=micros();
            packet(fd,1,7,2+j,tap,j?sizeof tap:0);
            MSG(fd,0,6,2+j,"RGBA8888/1536x2048");
            transfer(fd,rgba,FRAME,0);
            frame[i*3+j]=micros()-draw;
            CHECK(!memcmp(rgba,"\x10\x1b\x33\xff",4));
            CHECK(!memcmp(rgba+(1700*1536+300)*4,j==1?"\x28\x64\x5d\xff":"\x37\x5c\xbd\xff",4));
            for(size_t p=3;p<FRAME;p+=4) CHECK(rgba[p]==255);
        }

        puts("SG_THREE_FRAMES_OK");
        puts("SG_TOUCH_TOGGLE_OK");

        long closing=micros();
        MSG(fd,1,5,5,"");
        MSG(fd,0,5,5,"");
        stop[i]=micros()-closing;
        close(fd);
        reap(pid,NULL,t,0);
        cycle[i]=micros()-t;
        CHECK(descriptors()==count);
    }
    stats("ready",ready,N); stats("draw_plus_IPC",frame,N*3);
    stats("stop_ack_RTT",stop,N); stats("cycle",cycle,N);
    printf("SYSTEM_OK cycles=%d cpu_total_us=%ld peak_rss_KiB=%ld stable_parent_fds=%d\n",N,cpu,peak,count);
    sealed_frame(rgba);
    free(rgba);
}
static void __attribute__((unused)) power(void) {
    CHECK(!chdir("/fixtures"));
    CHECK(!mount(".",".",NULL,MS_BIND,NULL));
    CHECK(!mount(NULL,"/fixtures",NULL,MS_REMOUNT|MS_BIND|MS_RDONLY,NULL));
    CHECK(!chdir("/fixtures"));
    struct statvfs fs;
    CHECK(!statvfs(".",&fs) && (fs.f_flag & ST_RDONLY));
    int pipefd[2];
    CHECK(!pipe2(pipefd,O_CLOEXEC));
    long start=micros();
    pid_t pid=fork();
    CHECK(pid>=0);
    if(!pid) {
        if(dup2(pipefd[1],1)<0) _exit(126);
        execl(POWER,POWER,"--mock",".","--dry-run","--watch",(char *)NULL);
        _exit(127);
    }
    close(pipefd[1]);
    FILE *f=fdopen(pipefd[0],"r");
    CHECK(f);
    for(int i=0;i<3;i++) {
        char line[1024];
        CHECK(fgets(line,sizeof line,f));
        printf("POWER %s",line);
        CHECK(strstr(line,i?"Observing":"Revalidating"));
        CHECK(strstr(line,"\"authorized_ua\":null") && strstr(line,"\"dry_run\":true"));
        CHECK(strstr(line,"\"battery_ua\":-576000"));
    }
    CHECK(!kill(pid,SIGTERM));
    reap(pid,"power-watch",start,SIGTERM);
    fclose(f);
    puts("POWER_OK fixture_readonly");
}

static void suite(void) {
    int initial = descriptors();

    CHECK(geteuid() == 0);

    CHECK(mkdir(
        "/tmp/repados-rust-sandbox", 0755
    ) == 0);

    graphics();

    CHECK(rmdir(
        "/tmp/repados-rust-sandbox"
    ) == 0);

    CHECK(descriptors() == initial);

    errno = 0;

    CHECK(
        waitpid(-1, NULL, WNOHANG) == -1
        && errno == ECHILD
    );

    CHECK(geteuid() == 0);

    CHECK(prctl(
        PR_GET_SECCOMP, 0, 0, 0, 0
    ) == 0);

    puts("SG_SUPERVISOR_UNAFFECTED");
    puts("SG_CLEANUP_OK");
    puts("PHASE39D1D3_GRAPHICS_PASS");
    puts("PHASE39D1D4_SECURITY_PASS");
    puts("PHASE39D1D5A_STRESS_PASS");
}
