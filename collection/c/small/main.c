/* small - one translation unit, no headers of our own.
 *
 * The floor. If this does not compile, link, run and reproduce byte for byte,
 * nothing above it is worth measuring.
 */
#include <stdio.h>

static int fold(const int *values, int count) {
    int total = 0;
    for (int i = 0; i < count; i++) {
        total = total * 31 + values[i];
    }
    return total;
}

int main(void) {
    const int values[] = { 3, 5, 7, 11 };
    printf("small fold=%d\n", fold(values, 4));
    return 0;
}
