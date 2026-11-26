// A calculator you can actually use, in Java.
//
// Reads two numbers, one per line, and prints all four results.
//
// `new Scanner(System.in)` ONCE, and declared in the source rather than
// hidden: a Scanner BUFFERS what it reads, so two of them on `System.in`
// means the first swallows everything available and the second finds nothing.
// A calculator written with two would read one number and then throw, and the
// failure would look like bad input rather than bad code. Our compiler
// refuses a second one by name.
//
// THE CLASS NAME MATCHES THE FILE, because a JVM class carries its own name
// and the runtime refuses one that disagrees with the file it came from.
//
// WHY IT DOES NOT ASK WHICH OPERATOR, where the C, C++ and C# calculators
// beside it do: choosing after reading needs a comparison and a branch, and
// the form this compiles to has neither - it says so itself, "no blocks and
// no jumps". A gap in the compiler, written down rather than papered over.
import java.util.Scanner;

public class Calc {
    public static void main(String[] args) {
        Scanner in = new Scanner(System.in);
        int a = in.nextInt();
        int b = in.nextInt();
        System.out.println(a + " + " + b + " = " + (a + b));
        System.out.println(a + " - " + b + " = " + (a - b));
        System.out.println(a + " * " + b + " = " + (a * b));
        System.out.println(a + " / " + b + " = " + (a / b));
    }
}
