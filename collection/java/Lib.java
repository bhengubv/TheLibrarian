package collection;

import java.util.HashMap;
import java.util.Map;

/** The library half. `helper` is what a dependent cannot see. */
public final class Lib {
    private Lib() {}

    public static int add(int a, int b) {
        return helper(a) + b;
    }

    private static int helper(int a) {
        return a;
    }

    public static Map<String, Integer> table() {
        Map<String, Integer> m = new HashMap<>();
        m.put("one", 1);
        m.put("two", 2);
        m.put("three", 3);
        return m;
    }
}
