namespace tools {
void manage(int);
static void manage(double);
}
void tools::manage(int) {}
void tools::manage(double) {}

namespace alpha {
static void handle();
}
namespace beta {
void handle() {}
}

extern void perform();
void perform() {}

static void process(int*);
void process(const int*) {}
void process(int* items) {}

struct Pool {
    static void helper();
};
void Pool::helper() {}
