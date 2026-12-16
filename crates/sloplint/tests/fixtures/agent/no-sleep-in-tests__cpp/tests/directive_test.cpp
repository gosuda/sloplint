#include <chrono>
#include <thread>

namespace helpers {
void settle() {}
}

using namespace helpers;
using namespace std;

void wait_for_worker() {
    this_thread::sleep_for(chrono::milliseconds(20));
    this_thread::sleep_until(chrono::steady_clock::now() + chrono::milliseconds(5));
    settle();
}

namespace scoped {
void block_directive() {
    using namespace std::chrono_literals;
    std::this_thread::sleep_for(1s);
}
}
