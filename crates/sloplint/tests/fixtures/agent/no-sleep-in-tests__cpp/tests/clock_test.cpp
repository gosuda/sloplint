#include <chrono>
#include <thread>

namespace simulated::std::this_thread {
void sleep_for(::std::chrono::milliseconds) {}
}

namespace simulated::std::chrono {
::std::chrono::milliseconds milliseconds(int offset) {
    return ::std::chrono::milliseconds{offset + 5};
}
}

namespace simulated {
void compare_clocks() {
    std::this_thread::sleep_for(::std::chrono::milliseconds{10});
    ::std::this_thread::sleep_for(::std::chrono::milliseconds{10});
    ::std::this_thread::sleep_for(std::chrono::milliseconds(0));
}
}

namespace worker {
void poll(std::chrono::milliseconds delay) {
    std::this_thread::sleep_for(std::chrono::milliseconds{10});
    std::this_thread::sleep_for(std::chrono::microseconds(0x10u));
    std::this_thread::sleep_for(delay);
}
}
