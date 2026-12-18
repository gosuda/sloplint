#include <chrono>
#include <thread>

void floating_delays(std::chrono::duration<double> delay) {
    using namespace std::chrono_literals;
    std::this_thread::sleep_for(std::chrono::duration<double>{0x1p0});
    std::this_thread::sleep_for(std::chrono::duration<double>{0x0.1P+3});
    std::this_thread::sleep_for(std::chrono::duration<double>{0x0e0});
    std::this_thread::sleep_for(std::chrono::duration<double>{0x0f});
    std::this_thread::sleep_for(std::chrono::duration<float>{1e-3F});
    std::this_thread::sleep_for(0x0.8p0ms);
    std::this_thread::sleep_for(-std::chrono::duration<double>{-0x1p0});
    std::this_thread::sleep_for(delay);
}
