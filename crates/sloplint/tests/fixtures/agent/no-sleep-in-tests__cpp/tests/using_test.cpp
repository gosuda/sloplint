#include <chrono>
#include <thread>

namespace direct {
using namespace std::this_thread;
void wait() {
    sleep_for(std::chrono::milliseconds{10});
    sleep_until(std::chrono::steady_clock::now() + std::chrono::seconds{1});
    sleep_for(std::chrono::milliseconds{0});
}
}

namespace named {
using std::this_thread::sleep_for;
void wait() {
    sleep_for(std::chrono::milliseconds{10});
}
}

void block_import() {
    using ::std::this_thread::sleep_for;
    sleep_for(std::chrono::milliseconds{10});
    {
        auto sleep_for = [](std::chrono::milliseconds) {};
        sleep_for(std::chrono::milliseconds{10});
    }
    sleep_for(std::chrono::milliseconds{10});
}
