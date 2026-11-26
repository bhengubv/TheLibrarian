// A calculator you can actually use, in C#.
//
// Reads a number, an operator and a number - one per line - from standard
// input, and prints `A OP B = RESULT`.
//
// `Int32.Parse` AND NOT `int.Parse`: the compiler knows the type by its
// framework name and does not map the keyword alias onto it for member
// access. Both are real C#; only one of them compiles here.
//
// THREE READS RATHER THAN ONE SPLIT LINE, and that is a gap in our compiler
// rather than a choice of style: `string.Split` is not a member it knows yet,
// and it says so by name. Reading three lines needs nothing beyond
// `Console.ReadLine` and `int.Parse`, both of which it does know. The C and
// C++ calculators beside this one read the same three lines, because `scanf`
// skips newlines like any other whitespace.
//
// A CLASS WITH A STATIC Main, not top-level statements: handed a real file
// using those, this front end stops at the first one. Also a real gap, and
// also not this program's subject.
using System;

class Calculator
{
    static void Main()
    {
        string first = Console.ReadLine();
        string op = Console.ReadLine();
        string second = Console.ReadLine();
        if (first == null || op == null || second == null)
        {
            Console.WriteLine("give me three lines: NUMBER, OPERATOR, NUMBER");
            return;
        }

        int a = Int32.Parse(first);
        int b = Int32.Parse(second);
        int r;

        if (op == "+")
        {
            r = a + b;
        }
        else if (op == "-")
        {
            r = a - b;
        }
        else if (op == "*")
        {
            r = a * b;
        }
        else if (op == "/")
        {
            // THE ONE CASE THAT IS NOT A WRONG ANSWER BUT A FAULT. An integer
            // divide by zero throws, so it is caught before it happens.
            if (b == 0)
            {
                Console.WriteLine("cannot divide by zero");
                return;
            }
            r = a / b;
        }
        else
        {
            Console.WriteLine(op + " is not an operator I know");
            return;
        }

        Console.WriteLine(a + " " + op + " " + b + " = " + r);
    }
}
