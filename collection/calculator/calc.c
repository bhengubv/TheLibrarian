/* A basic arithmetic calculator, in C.
 *
 * `printf` is DECLARED HERE rather than included, because this program is
 * compiled by our own C compiler and the system include path is a set of
 * declared facts on its command line, never ambient state. The gate hands it
 * no -isystem, so a program that needed <stdio.h> would be testing the
 * harness's include flags instead of the compiler.
 */
int printf(const char *, ...);

int main(void) {
    int a = 7;
    int b = 5;
    printf("librarian calculator\n");
    printf("%d + %d = %d\n", a, b, a + b);
    printf("%d - %d = %d\n", a, b, a - b);
    printf("%d * %d = %d\n", a, b, a * b);
    printf("%d / %d = %d\n", a, b, a / b);
    return 0;
}
