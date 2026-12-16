int invoke(int);
namespace A {
struct W { virtual int tick(int); virtual int reset(int); int run(int); };
}
namespace B { using A::W; }
namespace C { using B::W; }
namespace D { using namespace A; }
namespace E { using D::W; }
int C::W::tick(int value) { return invoke(value); }
int E::W::reset(int value) { return invoke(value); }
int C::W::run(int value) { return invoke(value); }
