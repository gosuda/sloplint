#include <chrono>
#include <thread>

namespace fake::this_thread {
void sleep_for(::std::chrono::milliseconds) {}
}

namespace sandbox {
namespace std = fake;
}

namespace sandbox {
void poll() {
    std::this_thread::sleep_for(::std::chrono::milliseconds{10});
}
}

struct ManualClock {
    struct this_thread {
        static void sleep_for(::std::chrono::milliseconds) {}
    };
};

struct Scheduler {
    using std = ManualClock;
    void tick();
};

void Scheduler::tick() {
    std::this_thread::sleep_for(::std::chrono::milliseconds{10});
}

template<class std>
void advance() {
    std::this_thread::sleep_for(::std::chrono::milliseconds{10});
}

namespace this_thread {
void sleep_for(::std::chrono::milliseconds) {}
}

namespace lab {
namespace sim::this_thread {
void sleep_for(::std::chrono::milliseconds) {}
}
using namespace std;
using namespace sim;
void step() {
    this_thread::sleep_for(::std::chrono::milliseconds{10});
}
}

void test_clocks() {
    using std = ManualClock;
    std::this_thread::sleep_for(::std::chrono::milliseconds{10});
    fake::this_thread::sleep_for(::std::chrono::milliseconds{10});
    this_thread::sleep_for(::std::chrono::milliseconds{10});
    advance<ManualClock>();
}
