#include <stdio.h>
void deep() { printf("deep threw\n"); throw 7; }
void mid() { deep(); }
int main() {
    try {
        mid();
    } catch (int e) {
        printf("caught %d\n", e);
    }
    return 0;
}
