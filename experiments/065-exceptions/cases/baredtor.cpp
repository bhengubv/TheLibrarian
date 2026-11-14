extern "C" int puts(const char*);
struct Guard { ~Guard() { puts("guard ran"); } };
void f() { Guard g; throw 1; }
int main() {
    try { f(); } catch (int e) { puts("caught"); }
    return 0;
}
