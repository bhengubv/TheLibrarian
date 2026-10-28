using Collection.Library;

// Uses only what the Library publishes, which is the point: everything this
// file can see is in the reference assembly, and nothing it can see is an
// implementation detail. If a change to the Library is invisible here, this
// file compiles to the same thing and did not need recompiling.

var catalogue = new Catalogue();
catalogue.Add("identity", "by content, never by clock");
catalogue.Add("interface", "what dependents can see");

Console.WriteLine(catalogue.Describe());

if (catalogue.TryGet("identity", out var how))
{
    Console.WriteLine($"identity: {how}");
}

Console.WriteLine($"fold: {Identity.Fold(new[] { "a", "bb", "ccc" })}");
