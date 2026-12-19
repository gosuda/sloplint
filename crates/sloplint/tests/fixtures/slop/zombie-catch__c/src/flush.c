#define EXCEPTION_EXECUTE_HANDLER 1

void write_record(void);

void flush_record(void) {
    __try {
        write_record();
    }
    __except (EXCEPTION_EXECUTE_HANDLER) {
    }
}

void flush_batch(void) {
    __try {
        write_record();
    }
    __except ((1)) {
        /* Discard the failed write. */
    }
}

void literal_filters(void) {
    __try { write_record(); } __except (0x1) {}
    __try { write_record(); } __except ((unsigned)1) {}
    __try { write_record(); } __except (01) {}
    __try { write_record(); } __except (0b1) {}
    __try { write_record(); } __except ((0X01UL)) {}
    __try { write_record(); } __except ((long)(unsigned /* code */ int)(0B0000'0001ULL)) {}
    __try { write_record(); } __except ((int)1uwb) {}
}
