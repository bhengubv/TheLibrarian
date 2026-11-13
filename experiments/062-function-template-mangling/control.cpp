// WHAT G++ ACTUALLY WRITES for a function template's signature.
//
// The question this answers: after the template-argument list, does the ABI
// write the SUBSTITUTED parameter types or the DECLARED ones, with the
// template parameters still in them - and if the latter, exactly how is each
// shape spelled, including the substitution numbering around it.
//
// Nothing here is run. It is compiled only so that `nm` can be asked.

namespace ns {

template <class T, unsigned long N>
struct Vec {
    T data[N];
    unsigned long n;
};

// 1. the parameter IS the template parameter
template <class T>
T echo(T x) { return x; }

// 2. a pointer to it
template <class T>
void ptr(T *p) { (void)p; }

// 3. a const reference to it
template <class T>
void cref(const T &p) { (void)p; }

// 4. the same parameter twice - does the second become a substitution?
template <class T>
void twice(T a, T b) { (void)a; (void)b; }

// 5. a pointer and then the bare type
template <class T>
void mixed(T *a, T b) { (void)a; (void)b; }

// 6. NO parameter mentions T: only the argument list can tell two apart
template <class T>
void opaque(int a) { (void)a; }

// 7. a class template instantiated ON the parameters - the shape in the
//    recorded divergence
template <class T, unsigned long N>
void grow(T *p, Vec<T, N> &v) { (void)p; (void)v; }

// 8. a non-type parameter used as a VALUE in a type: an array bound
template <class T, unsigned long N>
void arr(T (&a)[N]) { (void)a; }

// 9. a non-type parameter alone
template <unsigned long N>
void nontype() {}

// 10. a class template instantiated on a FIXED argument, not a parameter
template <class T>
void fixed(Vec<char, 4> &v, T x) { (void)v; (void)x; }

// 11. the return type mentions the parameter and the parameters do not
template <class T>
T *make(int n) { (void)n; return 0; }

// 12. a member function template
struct Holder {
    template <class T>
    T *create(T seed) { (void)seed; return 0; }
    template <class T, unsigned long N>
    void stash(Vec<T, N> &v) { (void)v; }
};

// 13. a template taking a pointer to a function of its parameter
template <class T>
void callback(void (*f)(T), T x) { (void)f; (void)x; }

// 14. two parameters, second used first
template <class A, class B>
void swapped(B b, A a) { (void)a; (void)b; }

} // namespace ns

// 15. the same at global scope, to see the numbering without a namespace
template <class T>
void global(T *p, T q) { (void)p; (void)q; }

struct Thing { int x; };

void use() {
    ns::echo<int>(1);
    ns::echo<const char *>("x");
    ns::ptr<int>(0);
    ns::ptr<Thing>(0);
    ns::cref<Thing>(*(Thing *)0);
    ns::twice<int>(1, 2);
    ns::twice<const char *>("a", "b");
    ns::mixed<Thing>(0, *(Thing *)0);
    ns::opaque<int>(1);
    ns::opaque<Thing>(1);
    ns::Vec<const char *, 10> v;
    ns::grow<const char *, 10>(0, v);
    ns::Vec<int, 3> w;
    ns::grow<int, 3>(0, w);
    int a[7];
    ns::arr<int, 7>(a);
    ns::nontype<10>();
    ns::Vec<char, 4> f;
    ns::fixed<int>(f, 1);
    ns::make<Thing>(1);
    ns::Holder h;
    h.create<int>(1);
    h.stash<const char *, 10>(v);
    ns::callback<int>(0, 1);
    ns::swapped<int, Thing>(*(Thing *)0, 1);
    global<Thing>(0, *(Thing *)0);
}

// ----------------------------------------------------------------- part two
//
// The shapes the first part did not separate: a dependent nested name, a
// decayed array parameter, a top-level qualifier, a member template of a
// CLASS template (where the class's parameter is already an argument and only
// the function's own is a parameter), and a mixture of pattern and concrete
// arguments in one instantiation.

namespace ns2 {

template <class T, unsigned long N>
struct Box {
    T slot[N];
    typedef T value;
    // a member template of a class template: `T` here is the CLASS's
    // argument and `U` is this function's parameter
    template <class U>
    void mix(T a, U b) { (void)a; (void)b; }
};

// 16. a dependent nested name
template <class T>
void dep(typename T::value x) { (void)x; }

// 17. an array parameter, which decays
template <class T>
void decayed(T a[4]) { (void)a; }

// 18. a top-level qualifier on a parameter
template <class T>
void topconst(const T x) { (void)x; }

// 19. a reference return
template <class T>
T &refret(T *p) { return *p; }

// 20. a class template with one pattern argument and one fixed
template <class T>
void halfpattern(Box<T, 4> &b) { (void)b; }

// 21. the parameter is itself an instantiation
template <class T>
void whole(T x) { (void)x; }

// 22. a pointer to the dependent nested name
template <class T>
void depptr(typename T::value *x) { (void)x; }

// 23. the non-type parameter used in arithmetic in a type
template <class T, unsigned long N>
void arith(Box<T, N + 1> &b) { (void)b; }

} // namespace ns2

void use2() {
    ns2::Box<int, 4> b4;
    ns2::Box<char, 3> b3;
    ns2::dep<ns2::Box<int, 4> >(1);
    int a[4];
    ns2::decayed<int>(a);
    ns2::topconst<int>(1);
    int one = 1;
    ns2::refret<int>(&one);
    ns2::halfpattern<int>(b4);
    ns2::whole<ns2::Box<int, 4> >(b4);
    ns2::depptr<ns2::Box<int, 4> >(0);
    ns2::Box<char, 4> b4c;
    ns2::arith<char, 3>(b4c);
    b4.mix<const char *>(1, "x");
}

// --------------------------------------------------------------- part three
//
// The two shapes the gate found after the first two parts passed: a non-type
// parameter declared `int` rather than `unsigned long`, which is the
// difference between `Li` and `Lm` and so between two symbols; and a class
// template's OWN parameter used as an argument to another template inside a
// member template, where it is already substituted and so is a constant
// rather than a pattern.

namespace ns3 {

template <int SIZE>
struct Pool {
    char slot[SIZE];
};

// 24. a non-type parameter declared `int`: `Li4E`, not `Lm4E`
template <class T, int SIZE>
T *take(Pool<SIZE> &p) {
    (void)p;
    return 0;
}

// 25. a member template of a class template naming the CLASS's non-type
//     parameter as an argument
template <class T, int N>
struct Outer {
    template <class U>
    void inner(Pool<N> &p, U u) {
        (void)p;
        (void)u;
    }
    T held;
};

// 26. a CONST array parameter: the qualifier belongs to the element type,
//     which is what survives the decay
template <class T>
void constarr(const T a[4]) {
    (void)a;
}

// 27. a top-level const on a pointer parameter: stripped like any other
template <class T>
void ptrconst(T *const p) {
    (void)p;
}

} // namespace ns3

void use3() {
    ns3::Pool<4> p;
    ns3::take<int, 4>(p);
    ns3::Outer<char, 4> o;
    o.inner<const char *>(p, "x");
    const int ca[4] = {0, 0, 0, 0};
    ns3::constarr<int>(ca);
    int one = 0;
    ns3::ptrconst<int>(&one);
}
