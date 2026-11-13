using System;
class P {
    static void Try(int n) {
        try {
            if (n == 1) { throw new InvalidOperationException("one"); }
            if (n == 2) { throw new InvalidOperationException("two"); }
            Console.WriteLine("no throw");
        }
        catch (InvalidOperationException e) when (e.Message == "one") {
            Console.WriteLine("filtered: " + e.Message);
        }
        catch (InvalidOperationException e) {
            Console.WriteLine("general: " + e.Message);
        }
    }
    static void Main() { Try(0); Try(1); Try(2); }
}
