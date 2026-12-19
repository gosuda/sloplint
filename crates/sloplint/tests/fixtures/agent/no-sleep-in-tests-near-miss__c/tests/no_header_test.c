#include "fake_clock.h"

int wait_custom(void) {
    sleep(1);
    return 0;
}
