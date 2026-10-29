#include "shape.hpp"

namespace shape {

// The other member of the describe overload set, and the only caller of the
// constexpr function. Never mentions Rect.
int describe(int n) {
    return scaled(n);
}

}  // namespace shape
