#include <chrono>
#include <thread>

void positive_delays(std::chrono::milliseconds delay) {
    using namespace std::chrono_literals;
    std::this_thread::sleep_for(std::chrono::milliseconds{-0x1u});
    std::this_thread::sleep_for(std::chrono::milliseconds{-0xffff'ffff});
    std::this_thread::sleep_for(-std::chrono::duration<unsigned>{1});
    std::this_thread::sleep_for(-std::chrono::milliseconds{-5});
    std::this_thread::sleep_for(-(-1ms));
    std::this_thread::sleep_for(+1ms);
    std::this_thread::sleep_for(-delay);
    std::this_thread::sleep_for(-std::chrono::duration<int>{4'294'967'295LL});
}
