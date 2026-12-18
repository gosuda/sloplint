class Router {
    void process(double ratio);
public:
    void process(int level);
};
void Router::process(double) {}
void Router::process(int) {}

class Base {
public:
    virtual void handle(int level);
    void handle(double ratio);
};
void Base::handle(int) {}
void Base::handle(double) {}
