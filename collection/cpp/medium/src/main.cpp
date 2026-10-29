#include <cstdio>

#include "shape.hpp"
#include "text.hpp"

// Constructs a Rect, so it is the unit that depends on the class's size. Also
// the second instantiator of twice<int> and of Tagged<int> — the latter is
// what puts the same vtable and RTTI chain in two objects, which is the
// determinism question C does not have.
int main() {
    shape::Rect r(3, 4);
    shape::Tagged<int>* t = new shape::Tagged<int>(shape::twice(3));
    std::printf("%s %d %d %d %d\n", text::label(), shape::describe(r),
                shape::describe(5), shape::perimeter(r), t->value + t->tag() - 1);
    std::printf("%d\n", shape::unused_here(1));
    delete t;
    return 0;
}
