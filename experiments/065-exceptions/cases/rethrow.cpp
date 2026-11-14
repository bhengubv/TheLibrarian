#include <stdio.h>
void inner() {
    try {
        throw 1;
    } catch (int e) {
        printf("inner\n");
        throw;
    }
}
int main() {
    try {
        inner();
    } catch (int e) {
        printf("outer\n");
    }
    return 0;
}
