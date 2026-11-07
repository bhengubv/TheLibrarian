import java.util.HashMap;
import java.util.Map;

public class Catalogue {
    private final Map<String, String> entries = new HashMap<>();
    // a comment that changes nothing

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
