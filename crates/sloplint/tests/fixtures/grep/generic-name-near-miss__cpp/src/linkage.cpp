static void helper(int count = 0);
void helper(const int) {}

namespace tools {
void manage(int);
static void manage(double ratio);
}
void tools::manage(double) {}

namespace alpha {
static void handle();
}
namespace alpha {
void handle() {}
}

template <class T> static void process(T*);
template <class T> void process(T*) {}
