#include <stdio.h>
int main() {
    try {
        try { throw 1; } catch (int e) { printf("inner\n"); }
    } catch (int e) {
        printf("outer\n");
    }
    return 0;
}
