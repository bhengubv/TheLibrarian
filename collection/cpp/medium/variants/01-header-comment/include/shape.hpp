// The C++ Collection's shared header: one of each place C++ can hide a
// change, so that every pattern in experiments/015-cpp can be attributed to
// exactly the units it affects.
//
// Everything is inside a namespace, because that is what real C++ headers do
// and because a flat walk over the AST publishes the namespace as one
// declaration — which is the precision of hashing the whole file. The fixture
// is shaped to catch that rather than to avoid it.
#pragma once

namespace shape {

// A comment added here changes the bytes of this header and nothing else.

// A compile-time constant, evaluated in whoever expands it. C's macro, with a
// type.
constexpr int SCALE = 2;

// A class. Its layout is published whole and that is deliberate: `private`
// controls name lookup, not object layout, so a private field is genuinely
// part of what this class publishes. Where the field is added decides who
// moves — appended after w_ and h_, their offsets do not change, so a unit
// that only reads a field through an accessor is untouched while a unit that
// constructs one is not.
class Rect {
public:
    Rect(int w, int h) : w_(w), h_(h) {}
    int width() const { return w_; }
    int height() const { return h_; }
    // An in-class inline body. Emitted into every caller, so its body is
    // interface in a way a .cpp definition's is not.
    int area() const { return w_ * h_; }

private:
    int w_;
    int h_;
};

// A function template. The body is the interface: there is nothing else for a
// caller to instantiate. Two units instantiate twice<int>, so it is emitted in
// both objects under vague linkage — the case C has no equivalent of, and the
// one the determinism gate has to clear before any of this can be read.
template <typename T>
T twice(T v) {
    return v + v;
}

// A constexpr function. Like the template, its body reaches its callers.
constexpr int scaled(int n) {
    return n * SCALE;
}

// A class template with virtual functions. Instantiating it emits the vtable,
// the destructor and the whole RTTI chain into every unit that does, and the
// linker keeps one — vague linkage, which C has no equivalent of.
//
// It is here because `twice` turned out not to exercise it: at -O2 the
// optimiser inlines a one-line template and emits no COMDAT at all, so a
// fixture built only from `twice` clears the determinism gate without ever
// asking the question. A polymorphic class is the construct that survives,
// measured rather than assumed.
template <typename T>
struct Tagged {
    T value;
    explicit Tagged(T x) : value(x) {}
    virtual int tag() const { return 1; }
    virtual ~Tagged() = default;
};

// An overload set under one name. Overload resolution depends on the whole
// set, so adding a member of it is visible to every user of the name even when
// no call changes.
int describe(int n);
int describe(const Rect& r);

// Declared here, defined in a .cpp. The body is not the interface, and this is
// the one case C++ makes free in the same way C does.
int perimeter(const Rect& r);

// Declared and defined, and used by exactly one unit. The control for "a
// change to a declaration nobody reads".
int unused_here(int n);

}  // namespace shape
