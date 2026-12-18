#include <chrono>
#include <thread>

void pending_deadlines(std::chrono::steady_clock::time_point end, int count) {
    using namespace std::chrono_literals;
    std::this_thread::sleep_until(end);
    std::this_thread::sleep_until(std::chrono::steady_clock::now() - std::chrono::milliseconds{count});
    std::this_thread::sleep_until(std::chrono::steady_clock::now() - (-2ms));
    std::this_thread::sleep_until(std::chrono::steady_clock::now() - std::chrono::duration<int>{4'294'967'295LL});
    std::this_thread::sleep_until(std::chrono::steady_clock::now() + std::chrono::milliseconds{-1u});
    std::this_thread::sleep_until(std::chrono::steady_clock::now() + 1ms);
    std::this_thread::sleep_until(std::chrono::steady_clock::now() - std::chrono::years{300});
    std::this_thread::sleep_until(std::chrono::system_clock::now() - std::chrono::hours{1});
    using std::this_thread::sleep_until;
    sleep_until(std::chrono::steady_clock::now() - std::chrono::milliseconds{-1});
    sleep_until(std::chrono::high_resolution_clock::now());
}
