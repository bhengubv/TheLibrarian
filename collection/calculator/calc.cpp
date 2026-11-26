// A calculator you can actually use, in C++.
//
// Reads `A OP B` from standard input and prints `A OP B = RESULT`.
//
// A CLASS THAT HOLDS THE OPERANDS, with a constructor and member
// initialisers, so this row is about C++ rather than about C with another
// extension. tools/emitter.sh records why that matters: its first C++ program
// was the C one with `extern "C"` on the declaration, which asked whether the
// C++ front end can compile C, and a row that cannot be told from the one
// above it is not a test for its language.
//
// `extern "C"` stays on the two C library functions, because without it the
// calls are mangled and the linker goes looking for symbols nobody defines.
extern "C" int printf(const char *, ...);
extern "C" int scanf(const char *, ...);

class Calculator {
public:
    int a;
    int b;

    Calculator(int left, int right) : a(left), b(right) {}

    int sum() { return a + b; }
    int difference() { return a - b; }
    int product() { return a * b; }
    int quotient() { return a / b; }
    int divides() { return b != 0; }
};

int main() {
    int a;
    int b;
    char op;

    if (scanf("%d %c %d", &a, &op, &b) != 3) {
        printf("give me: NUMBER OPERATOR NUMBER\n");
        return 1;
    }

    Calculator c(a, b);
    int r;
    if (op == '+') {
        r = c.sum();
    } else if (op == '-') {
        r = c.difference();
    } else if (op == '*') {
        r = c.product();
    } else if (op == '/') {
        if (!c.divides()) {
            printf("cannot divide by zero\n");
            return 1;
        }
        r = c.quotient();
    } else {
        printf("%c is not an operator I know\n", op);
        return 1;
    }

    printf("%d %c %d = %d\n", c.a, op, c.b, r);
    return 0;
}
