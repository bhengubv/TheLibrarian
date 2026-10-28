namespace Collection.Library;

/// <summary>
/// A small public surface, deliberately ordinary. The point is not what it does
/// but what a dependent can see of it.
/// </summary>
public sealed class Catalogue
{
    private readonly Dictionary<string, string> _entries = new();

    private int _touches;

    private void Touch() => _touches++;

    public int Count => _entries.Count;

    public void Add(string key, string value)
    {
        _entries[key] = value;
    }

    public bool TryGet(string key, out string? value)
    {
        return _entries.TryGetValue(key, out value);
    }

    public string Describe()
    {
        return $"Catalogue with {_entries.Count} entries";
    }
}

public static class Identity
{
    public static int Fold(IEnumerable<string> parts)
    {
        var acc = 17;
        foreach (var part in parts)
        {
            acc = acc * 31 + part.Length;
        }
        return acc;
    }
}
