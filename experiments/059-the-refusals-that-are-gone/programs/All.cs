#define FEATURES
using System;
using System.Collections.Generic;
using System.Threading.Tasks;

delegate int Reduce(int acc, int x);

class Store<T>
{
    List<T> items = new List<T>();
    public int Count { get { return items.Count; } }
    public void Add(T x) { items.Add(x); }
    public T At(int i) { return items[i]; }
    public IEnumerable<T> All()
    {
        int i = 0;
        while (i < items.Count) { yield return items[i]; i = i + 1; }
    }
}

class Handle
{
    public string Name { get; set; }
    public void Dispose() { Console.WriteLine("closed " + Name); }
}

class P
{
    static int Fold(int[] xs, int seed, Reduce f)
    {
        int acc = seed;
        foreach (int x in xs) { acc = f(acc, x); }
        return acc;
    }

    static T Echo<T>(T x) { return x; }

    static IEnumerable<string> Words()
    {
        yield return "alpha";
        yield return "beta";
        yield break;
    }

    static async Task<int> SlowSum(int a, int b)
    {
        await Task.Delay(5);
        return a + b;
    }

    static async Task<int> Pipeline(int n)
    {
        int once = await SlowSum(n, n);
        int twice = await SlowSum(once, once);
        return twice;
    }

    static string Classify(int n)
    {
        switch (n)
        {
            case 0: return "zero";
            case 1:
            case 2: return "small";
            default: return "big";
        }
    }

    static int Risky(int n)
    {
        try
        {
            if (n < 0) { throw new ArgumentException("negative"); }
            if (n == 0) { throw new InvalidOperationException("zero"); }
            return 100 / n;
        }
        catch (ArgumentException e) when (e.Message == "negative")
        {
            Console.WriteLine("filter caught " + e.Message);
            return -1;
        }
        catch (Exception e)
        {
            Console.WriteLine("caught " + e.Message);
            return -2;
        }
        finally
        {
            Console.WriteLine("finally " + n);
        }
    }

    static void Main()
    {
#if FEATURES
        Console.WriteLine("-- preprocessor --");
#else
        Console.WriteLine("this branch must not compile in");
#endif

        Console.WriteLine("-- generics --");
        Store<string> s = new Store<string>();
        s.Add("one");
        s.Add("two");
        Console.WriteLine(s.Count);
        Console.WriteLine(s.At(1));
        Console.WriteLine(Echo(41));
        Console.WriteLine(Echo("forty-two"));

        Console.WriteLine("-- iterators --");
        foreach (string w in Words()) { Console.WriteLine(w); }
        foreach (string x in s.All()) { Console.Write(x); Console.Write(" "); }
        Console.WriteLine("");

        Console.WriteLine("-- delegates and closures --");
        int[] xs = new int[] { 1, 2, 3, 4 };
        Console.WriteLine(Fold(xs, 0, (a, x) => a + x));
        Console.WriteLine(Fold(xs, 1, (a, x) => a * x));
        int bias = 10;
        Func<int, int> biased = v => v + bias;
        Console.WriteLine(biased(5));
        bias = 100;
        Console.WriteLine(biased(5));
        List<Func<int>> made = new List<Func<int>>();
        int i = 0;
        while (i < 3) { int k = i; made.Add(() => k * 10 + bias); i = i + 1; }
        foreach (Func<int> f in made) { Console.Write(f()); Console.Write(" "); }
        Console.WriteLine("");

        Console.WriteLine("-- switch --");
        Console.WriteLine(Classify(0));
        Console.WriteLine(Classify(2));
        Console.WriteLine(Classify(9));

        Console.WriteLine("-- exceptions --");
        Console.WriteLine(Risky(4));
        Console.WriteLine(Risky(0));
        Console.WriteLine(Risky(-1));

        Console.WriteLine("-- using and lock --");
        using (Handle h = new Handle()) { h.Name = "file"; Console.WriteLine("open " + h.Name); }
        object gate = new object();
        lock (gate) { Console.WriteLine("locked"); }

        Console.WriteLine("-- dictionaries --");
        Dictionary<string, int> ages = new Dictionary<string, int>();
        ages["ada"] = 36;
        ages["grace"] = 45;
        int total = 0;
        foreach (KeyValuePair<string, int> kv in ages) { total = total + kv.Value; }
        Console.WriteLine(total);
        Console.WriteLine(ages.ContainsKey("ada"));

        Console.WriteLine("-- async --");
        Task<int> t = Pipeline(3);
        t.Wait();
        Console.WriteLine(t.Result);
    }
}
