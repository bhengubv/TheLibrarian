#include "shape.h"

int rect_area(const struct rect *r) {
    return r->w * r->h * SCALE;
}
