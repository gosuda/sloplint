#include <stdio.h>

int load(const char *path) {
    printf(path);
    printf("oops");
    return 0;
}

#define MSG "more"
void warn(const char *, ...);
void warnx(const char *, ...);

void report(const char *format) {
    warn(format, "long literal data");
    warnx(format, "long literal data");
    printf("%s", "long literal data");
    printf("error: " MSG " failed");
    printf(("operation failed while opening the file"));
    printf("left" "right");
}
