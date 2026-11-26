// A calculator you can actually use, in Java.
//
// Reads a number, an operator and a number, and applies THAT operator.
//
// ONE SCANNER, AND THAT IS NOT TIDINESS. A Scanner BUFFERS what it takes from
// the stream, so two of them on `System.in` means the first swallows
// everything and the second finds nothing - a calculator that reads one
// number and then throws, with a failure that looks like bad input rather
// than bad code. The compiler refuses a second one by name.
//
// `in.next()` AND NOT `in.nextLine()`. After `nextInt` the rest of that line
// is still waiting, so `nextLine` would return the empty string - the oldest
// trap in Java teaching. `next()` takes a word, which is what an operator is.
//
// `op.equals("+")` AND NOT `op == "+"`, AND THIS IS THE ONE THAT MATTERS.
// On the JVM `==` compares REFERENCES, so `in.next() == "+"` is false however
// the input is spelled - and the same expression between two literals is true,
// because the compiler pools them. So the bug passes every test written with
// literals and fails on real input. Our compiler refuses `==` between strings
// by name rather than compiling a comparison Java does not make.
//
// THE KOTLIN FILE BESIDE THIS ONE WRITES `op == "+"` and is correct, because
// Kotlin's `==` calls `equals`. Those two files end in the SAME bytecode,
// through the same encoder - so this operator is the sharpest difference the
// pair has, and it is one character wide.
//
// `+` JOINS A STRING AND A NUMBER HERE, which the Go file beside this one
// refuses on the same characters. The conversion is inserted by this
// compiler's binder rather than written by the programmer, which is what Java
// does.
//
// `b == 0` IS THE OTHER `==`, AND IT IS THE RIGHT OPERATOR HERE. On two ints
// Java's `==` compares values, so this line is correct where the one above it
// would have been a bug - which is why our compiler decides from the operand's
// type which of the two comparisons it is rather than from the operator alone.
//
// AND THE CHECK HAS TO HAPPEN BEFORE THE DIVISION. The JVM's `idiv` throws
// ArithmeticException on a zero divisor, the processor faults, and neither is
// a wrong answer somebody can read - so it is caught first, which is what the
// C file beside this one has always done.
import java.util.Scanner;

public class Calc {
    public static void main(String[] args) {
        Scanner in = new Scanner(System.in);
        int a = in.nextInt();
        String op = in.next();
        int b = in.nextInt();
        if (op.equals("+")) {
            System.out.println(a + " + " + b + " = " + (a + b));
        } else if (op.equals("-")) {
            System.out.println(a + " - " + b + " = " + (a - b));
        } else if (op.equals("*")) {
            System.out.println(a + " * " + b + " = " + (a * b));
        } else if (op.equals("/")) {
            if (b == 0) {
                System.out.println("cannot divide by zero");
            } else {
                System.out.println(a + " / " + b + " = " + (a / b));
            }
        } else {
            System.out.println(op + " is not an operator I know");
        }
    }
}
