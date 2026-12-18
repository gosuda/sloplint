class Filter {
    template<class T> void handle(T);
public:
    template<class T> void process(T);
private:
    void process(int);
    template<class T> void manage(T);
};
template<class T> void Filter::handle(T) {}
template<class T> void Filter::process(T) {}
void Filter::process(int) {}
template<class T> void Filter::manage(T) {}

template<class T> class Queue {
    template<class U> void handle(U);
public:
    void handle(T);
};
template<class T> template<class U> void Queue<T>::handle(U) {}
template<class T> void Queue<T>::handle(T) {}
