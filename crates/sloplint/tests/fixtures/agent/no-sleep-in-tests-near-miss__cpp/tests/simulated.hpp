#pragma once
#include <chrono>

namespace simulated {
struct Tick {};
constexpr bool sleep_for(Tick) { return true; }

struct TestBase {
    constexpr bool sleep_for(::std::chrono::milliseconds) { return true; }
};
}
