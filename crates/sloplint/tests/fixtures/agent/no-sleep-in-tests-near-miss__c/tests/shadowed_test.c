#include <time.h>
#include <unistd.h>

unsigned int sleep(unsigned int ticks);

int wait_ticks(unsigned int ticks) {
    sleep(ticks);
    return 0;
}

int wait_local(int (*nanosleep)(void)) {
    nanosleep();
    return 0;
}
