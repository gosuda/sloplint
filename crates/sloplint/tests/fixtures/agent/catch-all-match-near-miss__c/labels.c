typedef enum {
    MODE_IDLE,
    MODE_RUN,
    MODE_STOP,
} Mode;

int nested(Mode outer, Mode inner) {
    switch (outer) {
    case MODE_IDLE:
        switch (inner) {
        case MODE_RUN:
            return 1;
        default:
            return 2;
        }
    default:
        return 0;
    }
}

int configured(Mode mode) {
    switch (mode) {
#ifdef FAST_IDLE
    case MODE_IDLE:
        return 1;
#else
    case MODE_IDLE:
        return 2;
#endif
    default:
        return 0;
    }
}

int parenthesized_literals(int code) {
    switch (code) {
    case (1):
        return 1;
    case (2):
        return 2;
    default:
        return 0;
    }
}
