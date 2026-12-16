#include <cstdio>
void load(const char* path) {
    printf(path);
    printf("oops");
}

#define MSG "more"
extern "C" void warn(const char *, ...);
extern "C" void warnx(const char *, ...);

void report(const char* format) {
    warn(format, "long literal data");
    warnx(format, "long literal data");
    std::printf("%s", "long literal data");
    ::std::printf("%s", "long literal data");
    std/**/::printf("%s", "long literal data");
    std::/**/printf("%s", "long literal data");
    printf("error: " MSG " failed");
    printf(("operation failed while opening the file"));
    printf("left" "right");
}
