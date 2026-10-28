#include "shape.h"

int rect_perimeter(const struct rect *r, int inset) {
    return 2 * ((r->w - inset) + (r->h - inset));
}
