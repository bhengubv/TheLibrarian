using System;

delegate int Op(int a, int b);

class P
{
    static int Twice(int n) { return n * 2; }
    static int Apply(Func<int, int> f, int n) { return f(n); }

    static void Main()
    {
        Func<int, int> t = Twice;
        Console.WriteLine(t(5));

        Func<int, int> sq = x => x * x;
        Console.WriteLine(sq(6));

        Op add = (a, b) => a + b;
        Console.WriteLine(add(3, 4));

        int bump = 10;
        Func<int, int> plus = x => x + bump;
        Console.WriteLine(plus(1));
        bump = 100;
        Console.WriteLine(plus(1));

        Console.WriteLine(Apply(x => x - 1, 9));

        Action say = () => { Console.WriteLine("said"); };
        say();

        Action<string> echo = s => Console.WriteLine("echo " + s);
        echo("hey");

        Func<int, int, int> mul = (a, b) => { return a * b; };
        Console.WriteLine(mul(6, 7));
    }
}
