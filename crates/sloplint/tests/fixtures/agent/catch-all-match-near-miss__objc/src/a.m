int Pick(int code) {
    switch (code) {
        case 1:
            return 10;
        case 2:
            return 20;
        default:
            return 0;
    }
}

typedef enum {
    ModeOff,
    ModeOn
} Mode;

int IsOn(Mode mode) {
    switch (mode) {
        case ModeOn:
            return 1;
        default:
            return 0;
    }
}

int Lookup(Mode modes[], int i) {
    switch (modes[i]) {
        case ModeOff:
            return 10;
        case ModeOn:
            return 20;
        default:
            return 0;
    }
}
