int Pick(int flag) {
    if (flag) {
        return 1;
    } else {
        return 2;
    }
}

int Skip(int flag) {
    if (flag) return 0;
    else return 1;
}
