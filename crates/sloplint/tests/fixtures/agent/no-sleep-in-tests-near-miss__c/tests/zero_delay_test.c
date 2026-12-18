#include <unistd.h>

int yield_once(void) {
    sleep(0);
    usleep((0u));
    return 0;
}
