#include "shape.hpp"
#include "text.hpp"

namespace text {

const char* label() {
    return "rect";
}

}  // namespace text

namespace shape {

// The one unit that names nothing from the class, the template or the
// constexpr function. Whatever happens to those, this object must not move.
int unused_here(int n) {
    return n + text::WIDTH;
}

}  // namespace shape
