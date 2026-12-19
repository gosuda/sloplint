#include <chrono>
#include <thread>

void before_definition() {
    std::this_thread::sleep_for(std::chrono::milliseconds{10});
}

#define sleep_for(d) yield()
void macro_in_effect() {
    std::this_thread::sleep_for(std::chrono::milliseconds{10});
    std::this_thread::sleep_until(std::chrono::steady_clock::now() + std::chrono::seconds{1});
}
#undef sleep_for

void after_undef() {
    std::this_thread::sleep_for(std::chrono::milliseconds{10});
}

#define sleep_for yield
# undef /* restore the function */ sleep_for
void after_second_undef() {
    std::this_thread::sleep_for(std::chrono::milliseconds{10});
}
