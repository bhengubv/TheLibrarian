#include <stdio.h>
struct Base { int a; };
struct Derived : Base { int b; };
int main() {
    try {
        Derived d; d.a = 1; d.b = 2;
        throw d;
    } catch (const Base& b) {
        printf("caught base a=%d\n", b.a);
    }
    return 0;
}
