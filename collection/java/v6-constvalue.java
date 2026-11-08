import java.util.HashMap;
import java.util.Map;

public class Catalogue {
    public static final int LIMIT = 2;

    private final Map<String, String> entries = new HashMap<>();

    public Catalogue() {}

    public int count() {
        return entries.size();
    }

    public void add(String key, String value) {
        entries.put(key, value);
    }

    public String describe() {
        return "Catalogue with " + entries.size() + " entries";
    }
}
