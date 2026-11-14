#include <stdio.h>
int main() {
    int total = 0;
    for (int i = 0; i < 5; i++) {
        try {
            if (i % 2 == 0) throw i;
            total += 100;
        } catch (int e) {
            total += e;
        }
    }
    printf("total %d\n", total);
    return 0;
}
