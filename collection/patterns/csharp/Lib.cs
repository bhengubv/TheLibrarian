namespace Collection.Patterns;

public static class Lib
{
    public const int Limit = 10;

    private static int Helper(int a)
    {
        return a;
    }

    public static int Add(int a, int b)
    {
        return Helper(a) + b;
    }

    public static int Scaled(int n)
    {
        return n * Limit;
    }
}
