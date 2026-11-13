using System;
using System.Collections.Generic;

class Counter
{
    int n;
    public Func<int> Next() { return () => { n = n + 1; return n; }; }
    public int Value() { return n; }
}

class P
{
    static void Main()
    {
        Counter c = new Counter();
        Func<int> next = c.Next();
        Console.WriteLine(next());
        Console.WriteLine(next());
        Console.WriteLine(c.Value());

        List<Func<int>> fs = new List<Func<int>>();
        int i = 0;
        while (i < 3) { int k = i; fs.Add(() => k * 10); i = i + 1; }
        foreach (Func<int> f in fs) { Console.Write(f()); Console.Write(" "); }
        Console.WriteLine("");
    }
}
