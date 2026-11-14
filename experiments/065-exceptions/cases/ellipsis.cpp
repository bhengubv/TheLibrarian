#include <stdio.h>
int main() {
    try {
        throw 3.5;
    } catch (int i) {
        printf("int handler\n");
    } catch (...) {
        printf("caught something\n");
    }
    return 0;
}
