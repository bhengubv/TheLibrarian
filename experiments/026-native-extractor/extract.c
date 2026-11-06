/* The control for the reframed Plan 5 item E.
 *
 * The plugin route is closed on this toolchain: AOSP's clang-21 exports no
 * clang symbols, so an out-of-tree plugin either links its own copy of LLVM
 * (observed: heap corruption) or fails to resolve at load. That is a property
 * of this build, not of Linux.
 *
 * But the constraint was never "a plugin". What 021 and 022 measured is that
 * 70-86% of a derivation is writing an AST out as JSON and reading it back,
 * and the figure they gate - 49-62% of a compile - is (parse + walk) / compile,
 * where the parse is a SEPARATE one. A standalone tool that parses the unit
 * itself and walks the AST in process pays exactly that, and needs no symbol
 * export, no plugin, and no install: libclang.so is already here and exports
 * the C API.
 *
 * A plugin would still be cheaper - it shares the compile's parse instead of
 * paying its own - so this is the route the measurement already models rather
 * than the best possible one.
 *
 * This is the control, so it does the smallest thing that exercises the chain:
 * parse a real unit, walk its top-level declarations, attribute each to a file,
 * and report the same two numbers 022 got through the JSON pipeline. If they
 * disagree, the tool is seeing a different AST and nothing built on it counts.
 */
#include <clang-c/Index.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

/* The one thing in this control that is not portable: a monotonic clock.
 * POSIX spells it clock_gettime(CLOCK_MONOTONIC); Windows has no such
 * function and spells the same thing QueryPerformanceCounter, whose
 * frequency is fixed for the life of the process. Both are nanoseconds
 * off an arbitrary origin, which is all this file subtracts.
 */
#ifdef _WIN32
#include <windows.h>
static long long now_ns(void)
{
    static LARGE_INTEGER hz;
    if (!hz.QuadPart)
        QueryPerformanceFrequency(&hz);
    LARGE_INTEGER t;
    QueryPerformanceCounter(&t);
    return (long long)((double)t.QuadPart * 1e9 / (double)hz.QuadPart);
}
#else
static long long now_ns(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (long long)t.tv_sec * 1000000000LL + t.tv_nsec;
}
#endif

struct tally {
    const char *root;
    size_t root_len;
    unsigned total;
    unsigned ours;
    unsigned nofile;
};

static enum CXChildVisitResult visit(CXCursor c, CXCursor parent,
                                     CXClientData data)
{
    struct tally *t = (struct tally *)data;
    (void)parent;
    t->total++;

    CXFile file;
    unsigned line, col, off;
    clang_getFileLocation(clang_getCursorLocation(c), &file, &line, &col, &off);
    if (!file) {
        t->nofile++;
        return CXChildVisit_Continue;
    }
    CXString name = clang_getFileName(file);
    const char *s = clang_getCString(name);
    if (s && t->root_len && strncmp(s, t->root, t->root_len) == 0)
        t->ours++;
    clang_disposeString(name);

    /* Top level only: the same scope interface.rs walks. */
    return CXChildVisit_Continue;
}

int main(int argc, char **argv)
{
    if (argc < 3) {
        fprintf(stderr, "usage: %s <project-root> <unit.c> [clang args...]\n",
                argv[0]);
        return 2;
    }
    const char *root = argv[1];
    const char *unit = argv[2];

    long long t0 = now_ns();

    CXIndex idx = clang_createIndex(0, 0);
    if (!idx) {
        fprintf(stderr, "clang_createIndex failed\n");
        return 1;
    }
    /* Everything after the unit is passed through to the parser, so the tool
     * sees the unit under the project's own flags rather than under guesses. */
    CXTranslationUnit tu = clang_parseTranslationUnit(
        idx, unit, (const char *const *)(argv + 3), argc - 3, NULL, 0,
        CXTranslationUnit_None);
    if (!tu) {
        fprintf(stderr, "clang_parseTranslationUnit failed for %s\n", unit);
        return 1;
    }

    /* A parse that produced errors is not a parse whose AST can be trusted,
     * and "unknown" is never "unchanged". 003 reported a PASS for an input
     * that never compiled; this refuses instead. */
    unsigned diags = clang_getNumDiagnostics(tu), errors = 0;
    for (unsigned i = 0; i < diags; i++) {
        CXDiagnostic d = clang_getDiagnostic(tu, i);
        if (clang_getDiagnosticSeverity(d) >= CXDiagnostic_Error) {
            if (errors == 0) {
                CXString m = clang_formatDiagnostic(d, 0);
                fprintf(stderr, "first error: %s\n", clang_getCString(m));
                clang_disposeString(m);
            }
            errors++;
        }
        clang_disposeDiagnostic(d);
    }
    if (errors) {
        fprintf(stderr, "%u error(s) parsing %s; refusing to report counts\n",
                errors, unit);
        clang_disposeTranslationUnit(tu);
        clang_disposeIndex(idx);
        return 1;
    }

    struct tally t = {root, strlen(root), 0, 0, 0};
    clang_visitChildren(clang_getTranslationUnitCursor(tu), visit, &t);

    clang_disposeTranslationUnit(tu);
    clang_disposeIndex(idx);
    long long t1 = now_ns();

    double ms = (double)(t1 - t0) / 1e6;
    printf("librarian-extract: %u top-level declarations, %u inside %s, "
           "%u with no file, %.0f ms in process\n",
           t.total, t.ours, root, t.nofile, ms);
    return 0;
}
