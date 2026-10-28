#include <stdio.h>
#include "shape.h"
#include "text.h"

int main(void) {
    struct rect r = { 3, 4 };
    printf("%s area=%d perimeter=%d scaled=%d\n",
           shape_name(), rect_area(&r), rect_perimeter(&r), scaled(5));
    return 0;
}
