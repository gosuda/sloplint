#include <cstdlib>
int counter = 0;
const int LIMIT = 100;
void bump() {
    counter += 1;
}
void load() {
    counter = getenv("HOME") != nullptr ? 1 : 0;
}
int peek() {
    return counter + LIMIT;
}
int zulu, enabled,
    retries = 0;
int probe(), attempts;
void advance() {
    ++retries;
    attempts = LIMIT;
    zulu = retries;
}
