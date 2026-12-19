#include <cstdlib>
constexpr int LIMIT = 100;
extern int shared;
int snapshot = 0;
int fetch() {
    return snapshot + LIMIT;
}
int probe() {
    int local = snapshot;
    return local + 1;
}
