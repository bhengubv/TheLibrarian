// The floor. One unit, no project headers, nothing to propagate anywhere. If
// this does not reproduce byte for byte, nothing above it means anything.
//
// It still exercises what C's small program cannot: a class with inline
// members, a template instantiated at two types, and a constexpr evaluated at
// compile time.
#include <cstdio>

namespace small {

constexpr int grow(int n) {
    return n * 3;
}

template <typename T>
T twice(T v) {
    return v + v;
}

class Counter {
public:
    explicit Counter(int start) : n_(start) {}
    int next() { return ++n_; }
    int value() const { return n_; }

private:
    int n_;
};

}  // namespace small

int main() {
    small::Counter c(small::grow(2));
    c.next();
    std::printf("%d %d %.1f\n", c.value(), small::twice(7), small::twice(1.5));
    return 0;
}
