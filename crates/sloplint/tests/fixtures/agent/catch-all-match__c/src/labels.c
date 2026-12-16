typedef enum {
    MODE_IDLE,
    MODE_RUN,
    MODE_STOP,
} Mode;

int guarded(Mode mode) {
    switch (mode) {
#ifdef HAVE_IDLE
    case MODE_IDLE:
        return 1;
#endif
    case MODE_RUN:
        return 2;
    default:
        return 0;
    }
}

int parenthesized(Mode mode) {
    switch (mode) {
    case (MODE_IDLE):
        return 1;
    case MODE_RUN:
        return 2;
    default:
        return 0;
    }
}

int resumed(Mode mode) {
    switch (mode) {
    case MODE_IDLE:
        return 1;
    resume:
    case MODE_RUN:
        return 2;
    default:
        goto resume;
    }
}

int checked(Mode mode) {
    switch (mode) {
#ifndef NDEBUG
    default:
        return -1;
#endif
    case MODE_IDLE:
        return 1;
    case MODE_RUN:
        return 2;
    }
    return 0;
}
