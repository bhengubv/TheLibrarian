using System;
using System.Threading.Tasks;

class P
{
    static async Task<int> Add(int a, int b)
    {
        await Task.Delay(10);
        return a + b;
    }

    static async Task<int> Twice(int n)
    {
        int once = await Add(n, 0);
        int again = await Add(once, once);
        return again;
    }

    static async Task Say(string s)
    {
        await Task.Delay(5);
        Console.WriteLine(s);
    }

    static void Main()
    {
        Task<int> t = Add(2, 3);
        t.Wait();
        Console.WriteLine(t.Result);
        Task<int> u = Twice(7);
        u.Wait();
        Console.WriteLine(u.Result);
        Task v = Say("done");
        v.Wait();
    }
}
