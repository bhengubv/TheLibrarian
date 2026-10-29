#include "shape.hpp"

namespace shape {

// Instantiates twice<int>, and defines a function the header only declares.
// Also instantiates Tagged<int>, which is what puts a vtable and an RTTI chain
// in this object and in main.o under vague linkage. It is reached through a
// pointer the optimiser cannot see past, because a stack object's virtual call
// is devirtualised and emits nothing.
int perimeter(const Rect& r) {
    Tagged<int>* t = new Tagged<int>(r.width());
    int adjust = t->tag() - 1;
    delete t;
    return twice(r.width()) + twice(r.height()) + adjust + 1;
}

}  // namespace shape
