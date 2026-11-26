// A basic arithmetic calculator, in C++.
//
// A CLASS WITH A CONSTRUCTOR AND MEMBER INITIALISERS, so this row is about
// C++ rather than about C with another extension. tools/emitter.sh records
// why: its first C++ program was the C one with `extern "C"` on the
// declaration, which asked whether the C++ front end can compile C, and a row
// that cannot be told from the one above it is not a test for its language.
//
// `extern "C"` stays on printf, because without it the call is mangled and the
// linker goes looking for a `printf` nobody defines.
extern "C" int printf(const char *, ...);

class Calculator {
public:
    int a;
    int b;
    Calculator(int left, int right) : a(left), b(right) {}
    int sum() { return a + b; }
    int difference() { return a - b; }
    int product() { return a * b; }
    int quotient() { return a / b; }
};

int main() {
    Calculator c(7, 5);
    printf("librarian calculator\n");
    printf("%d + %d = %d\n", c.a, c.b, c.sum());
    printf("%d - %d = %d\n", c.a, c.b, c.difference());
    printf("%d * %d = %d\n", c.a, c.b, c.product());
    printf("%d / %d = %d\n", c.a, c.b, c.quotient());
    return 0;
}
