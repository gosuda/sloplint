#include <chrono>
#include <thread>

void expired_deadlines() {
    using namespace std::chrono_literals;
    std::this_thread::sleep_until(std::chrono::steady_clock::now() - std::chrono::hours{1});
    ::std::this_thread::sleep_until((::std::chrono::steady_clock::now()));
    std::this_thread::sleep_until((std::chrono::steady_clock::now()) + (-2ms));
    std::this_thread::sleep_until(std::chrono::steady_clock::now() - std::chrono::duration<int>{1});
    std::this_thread::sleep_until(std::chrono::steady_clock::now() - std::chrono::years{100});
    std::this_thread::sleep_until(std::chrono::steady_clock::now() + std::chrono::duration<double>{-0x1p-4});
    using std::this_thread::sleep_until;
    sleep_until(std::chrono::steady_clock::now() + 0ms);
    sleep_until(std::chrono::steady_clock::now() + std::chrono::milliseconds{-1});
}

void expired_with_directive() {
    using namespace std;
    this_thread::sleep_until(chrono::steady_clock::now() - chrono::seconds{1});
}
