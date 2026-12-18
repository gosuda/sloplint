#include <string>
std::string render_greeting(std::string name, bool loud);
std::string greet(std::string name, bool loud) { return render_greeting(name, loud); }
int invoke(int value);
namespace A {
struct W { virtual int tick(int value); virtual int reset(int value); };
}
namespace B { using A::W; }
namespace C { using namespace ::A; }
int B::W::tick(int value) { return invoke(value); }
int C::W::reset(int value) { return invoke(value); }
namespace D {
struct W { int run(int value); };
}
int D::W::run(int value) { return invoke(value); }
namespace Outer {
namespace Source { struct W { virtual int send(int value); }; }
namespace View { using namespace Source; }
int View::W::send(int value) { return invoke(value); }
}
