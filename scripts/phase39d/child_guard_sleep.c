#include <string.h>
#include <unistd.h>

int main(int argc, char **argv)
{
    if (argc == 2 && !strcmp(argv[1], "--diagnostic-tree")) {
        pid_t child = fork();
        if (child < 0 || (child == 0 && fork() < 0))
            return 1;
    }
    sleep(30);
    return 0;
}
