#include "shape.h"

int rect_area(const struct rect *r) {
    return r->h * r->w * SCALE;
}
