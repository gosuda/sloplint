#include <chrono>
#include <thread>
#define sleep_for(delay) yield()

void test_without_waiting() {
    std::this_thread::sleep_for(std::chrono::milliseconds{10});
}

#ifdef RESTORE_SLEEP
#undef sleep_for
#endif

void conditional_restore() {
    std::this_thread::sleep_for(std::chrono::milliseconds{10});
}
