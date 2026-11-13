// A control for the mangler: every shape its tests assert, so the expected
// strings come from g++ rather than from my reading of the ABI.
struct C {
    void set(int);
    int get() const;
    C(int);
    ~C();
    C operator+(C);
};
void C::set(int) {}
int C::get() const { return 0; }
C::C(int) {}
C::~C() {}
C C::operator+(C) { return *this; }

void f0() {}
void f1(int) {}
void f2(char, bool) {}
void f3(unsigned long, double) {}
void f4(char, signed char, unsigned char) {}
void f5(int*) {}
void f6(int&) {}
void f7(const char*) {}
void f8(char* const) {}
void f9(C*, C*) {}
void f10(C*, C) {}

namespace ns {
void g(int) {}
template <class T> struct Box {
    T v;
    T get();
};
template <class T> T Box<T>::get() { return v; }
template struct Box<int>;
}

enum Colour { Red };
void f11(Colour) {}

template <class T> T echo(T x) { return x; }
template int echo<int>(int);

extern "C" void plain(int) {}
int main() { return 0; }
