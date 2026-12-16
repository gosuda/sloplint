#include <stddef.h>
#include <time.h>
#include <unistd.h>

int wait_for_device(void) {
    sleep(1);
    usleep(500);
    return nanosleep(&(struct timespec){0, 1000000}, NULL) == 0;
}
