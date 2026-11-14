#include <stdio.h>
struct R { int n; };
int main() {
    try {
        R r; r.n = 5;
        throw r;
    } catch (const R& x) {
        printf("caught ref %d\n", x.n);
    }
    return 0;
}
