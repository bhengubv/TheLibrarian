#include <stdio.h>
int main() {
    printf("before\n");
    try {
        int x = 1;
        if (x == 2) throw 5;
    } catch (int e) {
        printf("never\n");
    }
    printf("after\n");
    return 0;
}
