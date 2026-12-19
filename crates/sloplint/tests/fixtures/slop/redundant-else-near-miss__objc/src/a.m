int Chain(int code) {
    if (code == 1) {
        return 10;
    } else if (code == 2) {
        return 20;
    } else {
        return 30;
    }
}

int Guarded(int flag) {
    if (flag) {
        return 1;
    }
    return 0;
}

int NamedCall(int flag) {
    if (flag) {
        Describe(flag);
    } else {
        Describe(0);
    }
    return flag;
}

int Shadowed(int flag) {
    int value = 1;
    if (flag) {
        return value;
    } else {
        int value = 2;
        return value;
    }
}
