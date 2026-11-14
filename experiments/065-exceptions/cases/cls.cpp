#include <stdio.h>
struct E { int code; };
int main() {
    try {
        E e; e.code = 9;
        throw e;
    } catch (E x) {
        printf("caught E code %d\n", x.code);
    }
    return 0;
}
