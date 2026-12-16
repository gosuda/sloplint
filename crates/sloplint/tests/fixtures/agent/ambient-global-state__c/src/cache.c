static int call_count;

int record_hit(void) {
    call_count += 1;
    return call_count;
}
