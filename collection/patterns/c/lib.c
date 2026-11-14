/* One of each construct the change patterns need. See ../README.md.
 *
 * `helper` is static, which in C is as private as a declaration gets: no
 * other translation unit can name it, so a change to its body is the case
 * that must stop here.
 */
#define LIMIT 10

static int helper(int a) {
    return a;
}

int add(int a, int b) {
    return helper(a) + b;
}

int scaled(int n) {
    return n * LIMIT;
}
