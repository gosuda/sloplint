#include <unistd.h>

/* Production code is outside the rule, as is a file without <unistd.h>. */
void idle(void) {
    sleep(2);
}

void unrelated_delay(void) {
    clock_nanosleep(0, 0, 0, 0);
}
