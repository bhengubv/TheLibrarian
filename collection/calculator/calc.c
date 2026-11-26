/* A calculator you can actually use, in C.
 *
 * Reads `A OP B` from standard input and prints `A OP B = RESULT`.
 *
 * WHY INPUT IS THE POINT. The first version of this file printed 7+5, 7-5,
 * 7*5 and 7/5 and exited - four sums fixed in the source. It passed a gate
 * called `calculator` and could not calculate anything anybody gave it. A
 * program that takes no input cannot be told from one that prints constants,
 * which is the same defect as a compiler gate whose program is a snippet
 * written beside the encoder.
 *
 * `printf` and `scanf` are DECLARED HERE rather than included, because this is
 * compiled by our own C compiler and the system include path is a set of
 * declared facts on its command line, never ambient state. The gate hands it
 * no -isystem.
 */
int printf(const char *, ...);
int scanf(const char *, ...);

int main(void) {
    int a;
    int b;
    char op;

    if (scanf("%d %c %d", &a, &op, &b) != 3) {
        printf("give me: NUMBER OPERATOR NUMBER\n");
        return 1;
    }

    int r;
    if (op == '+') {
        r = a + b;
    } else if (op == '-') {
        r = a - b;
    } else if (op == '*') {
        r = a * b;
    } else if (op == '/') {
        /* THE ONE CASE THE MACHINE WOULD TRAP ON. An integer divide by zero
         * is a hardware fault, not a wrong answer, so it is caught here. */
        if (b == 0) {
            printf("cannot divide by zero\n");
            return 1;
        }
        r = a / b;
    } else {
        printf("%c is not an operator I know\n", op);
        return 1;
    }

    printf("%d %c %d = %d\n", a, op, b, r);
    return 0;
}
