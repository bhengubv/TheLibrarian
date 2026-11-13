// THE MANGLED NAMES, ASKED OF g++ RATHER THAN DERIVED FROM THE SPECIFICATION.
//
// Every shape tinyxml2 produces: a class template in a namespace with a
// non-type argument, a nested class of an instantiation, a member of each, a
// const member, a nested enum as a parameter, a static data member, a vtable.
// The two compilers' symbol tables are diffed.
#include <cstddef>

namespace ns {

template <class T, size_t N>
class Vec {
public:
    Vec() : _mem(_pool), _size(0) {}
    void Push(T t) { _mem[_size] = t; ++_size; }
    T& operator[](size_t i) { return _mem[i]; }
    const T& operator[](size_t i) const { return _mem[i]; }
    size_t Size() const { return _size; }
    struct Cell {
        T value;
        Cell* next;
    };
    Cell* cell(size_t i) { return (Cell*)&_mem[i]; }
    T* _mem;
    T _pool[N];
    size_t _size;
};

class Base {
public:
    virtual ~Base() {}
    virtual int kind() const { return 0; }
    virtual int kind() { return 1; }
};

class Thing : public Base {
public:
    enum Mode { OFF, ON };
    Thing() : _n(0) {}
    virtual ~Thing() {}
    virtual int kind() const { return 2; }
    virtual int kind() { return 3; }
    void set(Mode m) { _n = (int)m; }
    void set(const char* s, size_t n) { _n = (int)n + (s ? 1 : 0); }
    int get() const { return _n; }
    static const char* label;
    Vec<const char*, 10> _names;
    Vec<Thing*, 4> _kids;
    int _n;
};

const char* Thing::label = "thing";

template <class T, size_t N>
T* grow(Vec<T, N>& v, T t)
{
    v.Push(t);
    return &v[0];
}

} // namespace ns

int main()
{
    ns::Thing t;
    t.set(ns::Thing::ON);
    t.set("x", 1);
    const ns::Thing& ct = t;
    int k = ct.kind() + t.kind() + t.get();
    ns::Vec<const char*, 10> v;
    const char** p = ns::grow(v, (const char*)"a");
    ns::Vec<ns::Thing*, 4> w;
    ns::Thing** q = ns::grow(w, &t);
    ns::Vec<const char*, 10>::Cell* c = v.cell(0);
    return k + (p != 0) + (q != 0) + (c != 0) + (int)v.Size() +
           (ns::Thing::label != 0);
}
