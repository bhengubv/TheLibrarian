#include "shape.h"

int rect_perimeter(const struct rect *r) {
    return 2 * (r->w + r->h);
}
