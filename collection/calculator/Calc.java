// A basic arithmetic calculator, in Java.
//
// THE CLASS NAME MATCHES THE FILE, because a JVM class carries its own name
// and the runtime refuses one that disagrees with the file it was loaded from.
//
// NO LOCAL VARIABLES, and that is a gap in the front end rather than a choice
// of style: `int a = 7;` needs `=` and a declaration, which this subset does
// not read yet. Written down rather than passed over, because the C, C++ and
// C# calculators beside this one DO use variables and a reader should know why
// three of the ten look different.
//
// `+` joining a string to a computed number is this row's question: the same
// characters are a TypeError in Python and a compile error in Go.
public class Calc {
    public static void main(String[] args) {
        System.out.println("librarian calculator");
        System.out.println("7 + 5 = " + (7 + 5));
        System.out.println("7 - 5 = " + (7 - 5));
        System.out.println("7 * 5 = " + (7 * 5));
        System.out.println("7 / 5 = " + (7 / 5));
    }
}
