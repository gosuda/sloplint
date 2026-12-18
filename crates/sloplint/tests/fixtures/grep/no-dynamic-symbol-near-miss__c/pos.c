#define LIMIT 1024

int capped(int n) {
    if (n > LIMIT) {
        return LIMIT;
    }
    return n;
}

static int dlsym(int offset, const char *label) {
    return offset + (label[0] != 0);
}

int locate(const char *name) {
    return dlsym(0, name);
}
