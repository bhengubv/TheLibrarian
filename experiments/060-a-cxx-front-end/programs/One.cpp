extern "C" int puts(const char *s);
extern "C" int printf(const char *fmt, ...);

class Counter {
    int n;
public:
    Counter() { n = 0; }
    Counter(int start) { n = start; }
    void bump() { n = n + 1; }
    int value() const { return n; }
};

class Shape {
public:
    virtual int area() { return 0; }
    virtual ~Shape() { }
};

class Square : public Shape {
    int side;
public:
    Square(int s) { side = s; }
    int area() { return side * side; }
};

class Rect : public Shape {
    int w;
    int h;
public:
    Rect(int a, int b) { w = a; h = b; }
    int area() { return w * h; }
};

int twice(int n) { return n * 2; }
double twice(double d) { return d * 2.0; }

template <class T> T biggest(T a, T b) { return a > b ? a : b; }

void grow(int &r) { r = r + 10; }

int main() {
    puts("-- classes --");
    Counter c;
    c.bump();
    c.bump();
    printf("%d\n", c.value());
    Counter d(40);
    d.bump();
    printf("%d\n", d.value());

    puts("-- virtual --");
    Square s(5);
    Rect r(3, 4);
    Shape *shapes[2];
    shapes[0] = &s;
    shapes[1] = &r;
    printf("%d %d\n", shapes[0]->area(), shapes[1]->area());

    puts("-- overloads --");
    printf("%d\n", twice(21));
    printf("%d\n", (int)twice(1.5));

    puts("-- templates --");
    printf("%d\n", biggest(3, 9));

    puts("-- references --");
    int v = 5;
    grow(v);
    printf("%d\n", v);
    return 0;
}
