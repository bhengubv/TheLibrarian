#include <stdio.h>
int main() {
    try {
        throw "text";
    } catch (const char* s) {
        printf("caught %s\n", s);
    }
    return 0;
}
