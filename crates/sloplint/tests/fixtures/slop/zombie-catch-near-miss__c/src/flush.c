#define EXCEPTION_EXECUTE_HANDLER 1
#define EXCEPTION_CONTINUE_SEARCH 0
#define EXCEPTION_CONTINUE_EXECUTION (-1)

void write_record(void);
void mark_failed(void);
int report_failure(void);

void flush_record(void) {
    __try {
        write_record();
    }
    __except (EXCEPTION_EXECUTE_HANDLER) {
        mark_failed();
    }
}

void filtered_writes(void) {
    __try { write_record(); }
    __except (EXCEPTION_CONTINUE_SEARCH) {}
    __try { write_record(); }
    __except (EXCEPTION_CONTINUE_EXECUTION) {}
    __try { write_record(); }
    __except (report_failure()) {}
}

void cleanup(void) {
    __try { write_record(); }
    __finally {
        __try { write_record(); }
        __except (EXCEPTION_EXECUTE_HANDLER) {}
    }
}

typedef int Decision;

void uncertain_filters(void) {
    __try { write_record(); } __except ((unsigned)0x0) {}
    __try { write_record(); } __except (-1) {}
    __try { write_record(); } __except (0x1f) {}
    __try { write_record(); } __except ((int)1.0) {}
    __try { write_record(); } __except ((int)(long double)1) {}
    __try { write_record(); } __except ((int)(long long)(int *)1) {}
    __try { write_record(); } __except ((Decision)1) {}
    __try { write_record(); } __except ((int)report_failure()) {}
    __try { write_record(); } __except (report_failure() ? (unsigned)1 : 0) {}
}
