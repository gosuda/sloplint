static const int LIMIT = 1024;

int capped(int n) {
    if (n > LIMIT) {
        return LIMIT;
    }
    return n;
}

/* Only read: a mutable global no function assigns is not ambient input. */
static int read_only_count = 4;

int scaled(int n) {
    return n * read_only_count;
}

/* A block-local declaration shadows the global; the write is not ambient. */
static int shadowed;

int shadow_writer(int n) {
    int shadowed = n;
    shadowed += 1;
    return shadowed;
}

/* A function argument shadows the global name. */
static int limit;

int clamp(int limit) {
    limit = limit < 0 ? 0 : limit;
    return limit;
}

/* The environment read sits in a function that writes no global. */
#include <stdlib.h>

int from_environment(void) {
    const char *raw = getenv("LIMIT");
    return raw == NULL ? 0 : 1;
}
