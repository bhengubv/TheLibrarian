// One of each construct the change patterns need. See ../README.md.
//
// `helper` is in an unnamed namespace, which is C++'s way of saying no other
// translation unit can name it.
namespace {

int helper(int a) {
    return a;
}

}  // namespace

namespace lib {

const int LIMIT = 10;

int add(int a, int b) {
    return helper(a) + b;
}

int scaled(int n) {
    return n * LIMIT;
}

}  // namespace lib
