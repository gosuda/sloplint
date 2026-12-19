#include <chrono>
#include <thread>

void yield_without_waiting() {
    std::this_thread::sleep_for(std::chrono::milliseconds{0});
    ::std::this_thread::sleep_for(::std::chrono::microseconds((0x0u)));
    std::this_thread::sleep_for(std::chrono::seconds{/* immediate */ 0'000LL});
    std::this_thread::sleep_for(std::chrono::nanoseconds{});
    std::this_thread::sleep_for(std::chrono::milliseconds::zero());
    std::this_thread::sleep_for(std::chrono::seconds(-1));
    using namespace std::chrono_literals;
    std::this_thread::sleep_for(0ms);
}

void yield_with_directive() {
    using namespace std;
    this_thread::sleep_for(chrono::milliseconds(0));
}

using SleepResult = decltype(std::this_thread::sleep_for(std::chrono::milliseconds{5}));

void signed_immediate_delays() {
    using namespace std::chrono_literals;
    std::this_thread::sleep_for(std::chrono::milliseconds{-0x1});
    std::this_thread::sleep_for(std::chrono::milliseconds{-0B1});
    std::this_thread::sleep_for(std::chrono::milliseconds{-01});
    std::this_thread::sleep_for(std::chrono::seconds(-0xF'FLL));
    std::this_thread::sleep_for(-1ms);
    std::this_thread::sleep_for(+(-1ms));
    std::this_thread::sleep_for(-std::chrono::milliseconds{5});
    std::this_thread::sleep_for(-(std::chrono::seconds(2)));
    std::this_thread::sleep_for(-std::chrono::duration<int>{1});
    std::this_thread::sleep_for(+std::chrono::milliseconds::zero());
}
