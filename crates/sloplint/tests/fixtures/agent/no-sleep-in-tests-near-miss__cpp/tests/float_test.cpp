#include <chrono>
#include <thread>

void immediate_floats() {
    using namespace std::chrono_literals;
    std::this_thread::sleep_for(std::chrono::duration<double>{0x0p0});
    std::this_thread::sleep_for(std::chrono::duration<float>{0X0.0P-2F});
    std::this_thread::sleep_for(std::chrono::duration<double>{-0x1.8p-3});
    std::this_thread::sleep_for(std::chrono::duration<long double>{0.0e+12L});
    std::this_thread::sleep_for(std::chrono::duration<float>{0.f});
    std::this_thread::sleep_for(0e-5ms);
    std::this_thread::sleep_for(0x0p+3s);
}
