using System;
using System.Collections.Generic;

class Box<T>
{
    T held;
    public Box(T v) { held = v; }
    public T Get() { return held; }
    public void Set(T v) { held = v; }
}

class Pair<K, V>
{
    public K Key { get; set; }
    public V Value { get; set; }
}

class P
{
    static T Echo<T>(T x) { return x; }
    static int Count<T>(T[] xs) { return xs.Length; }

    static void Main()
    {
        Box<int> bi = new Box<int>(7);
        Console.WriteLine(bi.Get());
        bi.Set(9);
        Console.WriteLine(bi.Get());

        Box<string> bs = new Box<string>("hi");
        Console.WriteLine(bs.Get());

        Pair<string, int> p = new Pair<string, int>();
        p.Key = "age";
        p.Value = 41;
        Console.WriteLine(p.Key + "=" + p.Value);

        Console.WriteLine(Echo(3));
        Console.WriteLine(Echo("four"));
        Console.WriteLine(Count(new int[] { 1, 2, 3 }));

        List<int> xs = new List<int>();
        xs.Add(10);
        xs.Add(20);
        Console.WriteLine(xs.Count);
        Console.WriteLine(xs[1]);
        xs[1] = 21;
        Console.WriteLine(xs[1]);
        Console.WriteLine(xs.Contains(10));

        Dictionary<string, int> d = new Dictionary<string, int>();
        d.Add("a", 1);
        d["b"] = 2;
        Console.WriteLine(d["a"] + d["b"]);
        Console.WriteLine(d.ContainsKey("c"));
    }
}
