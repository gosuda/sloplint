int sum_values(const int *values, int count);

int run_batch(void) {
    return sum_values((const int[]){
        1,
        2,
        3,
        4,
        5,
        6,
        7,
        8,
        9,
        10,
        11,
        12,
        13,
        14,
        15,
    }, 15);
}
