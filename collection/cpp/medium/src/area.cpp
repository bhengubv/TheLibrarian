#include "shape.hpp"

namespace shape {

// Reads a field through an inline accessor and never constructs a Rect, so a
// private field appended to the class does not reach this unit.
int describe(const Rect& r) {
    return r.area();
}

}  // namespace shape
