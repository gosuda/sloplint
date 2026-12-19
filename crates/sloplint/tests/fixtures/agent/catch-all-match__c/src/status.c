typedef enum {
    STATUS_OK,
    STATUS_RETRY,
    STATUS_FAIL,
} Status;

int classify(Status status) {
    switch (status) {
    case STATUS_OK:
        return 1;
    case STATUS_RETRY:
        return 2;
    default:
        return 0;
    }
}
