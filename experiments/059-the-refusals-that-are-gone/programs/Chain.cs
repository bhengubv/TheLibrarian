using System;
using System.Collections.Generic;
class P {
    static void Main() {
        List<Func<int>> fs = new List<Func<int>>();
        int bump = 100;
        int i = 0;
        while (i < 3) { int k = i; fs.Add(() => k * 10 + bump); i = i + 1; }
        foreach (Func<int> f in fs) { Console.Write(f()); Console.Write(" "); }
        Console.WriteLine("");
        bump = 200;
        Console.WriteLine(fs[0]());
    }
}
