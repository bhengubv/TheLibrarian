package patterns;

/** One of each construct the change patterns need. See ../README.md. */
public final class Lib {
    public static final int LIMIT = 10;

    private Lib() {}

    private static int helper(int a) {
        return a;
    }

    public static int add(int a, int b) {
        return helper(a) + b;
    }

    public static int scaled(int n) {
        return n * LIMIT;
    }
}
