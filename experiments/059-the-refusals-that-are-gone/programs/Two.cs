using System;

class Res
{
    public string Name { get; set; }
    public void Dispose() { Console.WriteLine("disposed " + Name); }
}

class P
{
    static int Risky(int n)
    {
        try
        {
            if (n == 0) { throw new InvalidOperationException("zero"); }
            return 100 / n;
        }
        catch (InvalidOperationException e)
        {
            Console.WriteLine("caught: " + e.Message);
            return -1;
        }
        finally
        {
            Console.WriteLine("finally " + n);
        }
    }

    static string Grade(int n)
    {
        switch (n)
        {
            case 1:
            case 2:
                return "low";
            case 3:
                return "mid";
            default:
                return "high";
        }
    }

    static int SkipOdds(int[] xs)
    {
        int total = 0;
        for (int i = 0; i < xs.Length; i = i + 1)
        {
            if (xs[i] % 2 == 1) { continue; }
            total = total + xs[i];
        }
        return total;
    }

    static void Main()
    {
        Console.WriteLine(Risky(4));
        Console.WriteLine(Risky(0));

        Console.WriteLine(Grade(2));
        Console.WriteLine(Grade(3));
        Console.WriteLine(Grade(9));

        int[] xs = new int[] { 1, 2, 3, 4, 5, 6 };
        Console.WriteLine(SkipOdds(xs));

        foreach (int x in xs) { Console.Write(x); }
        Console.WriteLine("");

        foreach (char ch in "abc") { Console.Write(ch); }
        Console.WriteLine("");

        using (Res r = new Res()) { r.Name = "file"; Console.WriteLine("using body"); }

        object o = new object();
        lock (o) { Console.WriteLine("locked"); }

        string s = "ab" + "c";
        Console.WriteLine(s == "abc");

        double[] ds = new double[] { 1.5, 2.5 };
        Console.WriteLine(ds[0] + ds[1]);

        char[] cs = new char[] { 'x', 'y' };
        Console.WriteLine(cs[1]);
    }
}
