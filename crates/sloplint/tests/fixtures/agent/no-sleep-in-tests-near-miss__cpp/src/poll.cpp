#include <chrono>
#include <thread>

void poll_worker() {
    std::this_thread::sleep_for(std::chrono::milliseconds{10});
}
