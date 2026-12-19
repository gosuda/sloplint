#include <thread>
#include "simulated.hpp"

using namespace std::this_thread;
constexpr bool argument_lookup() {
    return sleep_for(simulated::Tick{});
}
static_assert(argument_lookup());

struct FakeClock : simulated::TestBase {
    constexpr bool inherited() {
        return sleep_for(std::chrono::milliseconds{1});
    }
};
static_assert(FakeClock{}.inherited());

void immediate() {
    using std::this_thread::sleep_for;
    sleep_for(-std::chrono::milliseconds{3u});
}
