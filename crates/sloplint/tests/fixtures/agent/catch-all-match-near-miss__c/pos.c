enum color { RED = 3, GREEN = 4 };

int describe(int c) {
    switch (c) {
    case 1:
        return 1;
    case 2:
        return 2;
    default:
        return 0;
    }
}

int single_before_default(int c) {
    switch (c) {
    case 1:
        return 1;
    default:
        return 0;
    }
}

int expression_scrutinee(int a, int b) {
    switch (a + b) {
    case RED:
        return 1;
    case GREEN:
        return 2;
    default:
        return 0;
    }
}
