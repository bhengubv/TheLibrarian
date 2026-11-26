// A basic arithmetic calculator, in C#.
//
// A CLASS WITH A STATIC Main, not top-level statements. Measured 2026-11-26:
// handed a real file using top-level statements, our C# front end stops at the
// first one - "expected class, struct, interface, enum or delegate, found
// var". That is a real gap and it is not this program's subject.
using System;

class Calculator
{
    static void Main()
    {
        int a = 7;
        int b = 5;
        Console.WriteLine("librarian calculator");
        Console.WriteLine(a + " + " + b + " = " + (a + b));
        Console.WriteLine(a + " - " + b + " = " + (a - b));
        Console.WriteLine(a + " * " + b + " = " + (a * b));
        Console.WriteLine(a + " / " + b + " = " + (a / b));
    }
}
