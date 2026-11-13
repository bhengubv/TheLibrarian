using System;
using System.Collections.Generic;
class P {
    static void Main() {
        List<string> names = new List<string>();
        names.Add("ada");
        names.Add("grace");
        foreach (string n in names) { Console.WriteLine(n); }
        int total = 0;
        List<int> ns = new List<int>();
        ns.Add(1); ns.Add(2); ns.Add(3);
        foreach (int n in ns) { if (n == 2) { continue; } total = total + n; }
        Console.WriteLine(total);
        Dictionary<string, int> d = new Dictionary<string, int>();
        d["a"] = 1;
        d["b"] = 2;
        int sum = 0;
        foreach (KeyValuePair<string, int> kv in d) { sum = sum + kv.Value; }
        Console.WriteLine(sum);
    }
}
