#include <chrono>
#include <thread>

namespace shadow {
using namespace std::this_thread;
void by_parameter(void (*sleep_for)(std::chrono::milliseconds)) {
    sleep_for(std::chrono::milliseconds{10});
}
void by_local() {
    auto sleep_for = [](std::chrono::milliseconds) {};
    sleep_for(std::chrono::milliseconds{10});
}
void by_capture() {
    auto poll = [sleep_for = [](std::chrono::milliseconds) {}] {
        sleep_for(std::chrono::milliseconds{10});
    };
    poll();
}
}

namespace simulated::std::this_thread {
void sleep_until(::std::chrono::steady_clock::time_point) {}
}
namespace simulated {
using std::this_thread::sleep_until;
void wait() {
    sleep_until(::std::chrono::steady_clock::now());
}
}

namespace overload {
using namespace std::this_thread;
void sleep_for(std::chrono::milliseconds) {}
void wait() {
    sleep_for(std::chrono::milliseconds{10});
}
}
