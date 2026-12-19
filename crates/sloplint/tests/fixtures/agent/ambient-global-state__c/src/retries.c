#include <stdlib.h>

static int retries;

int retry_budget(void) {
    const char *raw = getenv("MAX_RETRIES");
    retries = raw == NULL ? 3 : 0;
    return retries;
}
