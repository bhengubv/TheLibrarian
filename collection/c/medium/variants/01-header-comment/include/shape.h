/* shape.h - the header every unit in this program includes.
 *
 * It deliberately holds one of each thing a C header can hide a change behind:
 * a macro, a struct layout, a static inline body, and declarations that
 * different units use different subsets of. Under the timestamp rule a change
 * to any line of this file rebuilds every unit below it.
 */
#ifndef SHAPE_H
#define SHAPE_H

#define SCALE 2

/* A rectangle, in whatever units the caller is working in. */
struct rect {
    int w;
    int h;
};

static inline int doubled(int n) { return n + n; }

int rect_area(const struct rect *r);
int rect_perimeter(const struct rect *r);
int scaled(int n);
const char *shape_name(void);

#endif
