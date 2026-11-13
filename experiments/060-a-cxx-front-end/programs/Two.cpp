extern "C" int puts(const char *s);
extern "C" int printf(const char *fmt, ...);

class Res {
    int id;
public:
    Res(int i) : id(i) { printf("open %d\n", id); }
    ~Res() { printf("close %d\n", id); }
    int get() const { return id; }
};

class Vec2 {
public:
    int x;
    int y;
    Vec2() : x(0), y(0) { }
    Vec2(int a, int b) : x(a), y(b) { }
    Vec2 operator+(Vec2 o) { return Vec2(x + o.x, y + o.y); }
    bool operator==(Vec2 o) const { return x == o.x && y == o.y; }
};

template <class T>
class Box {
    T held;
public:
    Box(T v) : held(v) { }
    T get() const { return held; }
    void set(T v) { held = v; }
};

class Animal {
public:
    virtual const char *name() { return "animal"; }
    virtual ~Animal() { }
};
class Dog : public Animal {
public:
    const char *name() { return "dog"; }
};

namespace geo {
int area(int w, int h) { return w * h; }
}

int main() {
    puts("-- ctor and dtor --");
    {
        Res a(1);
        Res b(2);
        printf("inside %d %d\n", a.get(), b.get());
    }
    puts("-- operators --");
    Vec2 p(1, 2);
    Vec2 q(10, 20);
    Vec2 r = p + q;
    printf("%d %d\n", r.x, r.y);
    Vec2 same(11, 22);
    printf("%d\n", r == same ? 1 : 0);

    puts("-- class template --");
    Box<int> bi(7);
    bi.set(8);
    printf("%d\n", bi.get());
    Box<Vec2> bv(p);
    printf("%d\n", bv.get().x);

    puts("-- new and delete --");
    Animal *an = new Dog();
    puts(an->name());
    delete an;
    int *n = new int(99);
    printf("%d\n", *n);
    delete n;

    puts("-- namespace --");
    printf("%d\n", geo::area(6, 7));
    return 0;
}
