#include <stdio.h>
int main() {
    try {
        throw 1;
    } catch (double d) {
        printf("double handler\n");
    } catch (int i) {
        printf("int handler\n");
    }
    return 0;
}
