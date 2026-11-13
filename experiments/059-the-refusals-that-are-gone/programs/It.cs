using System;
using System.Collections.Generic;

class P
{
    static IEnumerable<int> Upto(int n)
    {
        int i = 0;
        while (i < n) { yield return i; i = i + 1; }
    }

    static IEnumerable<string> Two()
    {
        yield return "first";
        yield return "second";
    }

    static IEnumerable<int> Evens(int n)
    {
        int i = 0;
        while (i < n) { if (i % 2 == 0) { yield return i; } i = i + 1; }
        yield break;
    }

    static void Main()
    {
        foreach (int x in Upto(4)) { Console.Write(x); }
        Console.WriteLine("");
        foreach (string s in Two()) { Console.WriteLine(s); }
        foreach (int x in Evens(10)) { Console.Write(x); Console.Write(" "); }
        Console.WriteLine("");
        IEnumerable<int> seq = Upto(3);
        foreach (int x in seq) { Console.Write(x); }
        foreach (int x in seq) { Console.Write(x); }
        Console.WriteLine("");
    }
}
