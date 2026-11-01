/* The spike for porting interface.rs's walk onto libclang.
 *
 * WHY THIS IS NOT A PORT, WHICH DECIDES WHAT HAS TO BE PROVED FIRST.
 *
 * `interface.rs` renders a canonical string from arbitrary fields of clang's
 * AST JSON, with an OMIT list of ten keys dropped because each one was caught
 * by a failed measurement. libclang's C API does not expose arbitrary node
 * fields - it exposes CURSORS: kind, spelling, type, children, USR. A
 * byte-identical rendering is impossible, so this is a SECOND extraction
 * scheme whose keys differ from the JSON scheme's, not a reimplementation of
 * it. A second scheme needs its own validation, and this is that validation
 * rather than the scheme's shipping form.
 *
 * One thing the cursor API gives for free. Half of OMIT exists to strip
 * per-unit contamination - `isUsed`, `isReferenced`, `needsImplicit` - which
 * made a header's published surface depend on which .c file read it. **The
 * cursor API does not expose those flags at all**, so that entire class of
 * defect cannot leak in here. The other half of OMIT - ids, locations, ranges -
 * is equally absent, because a cursor carries no addresses and this renders no
 * locations.
 *
 * WHAT IT RENDERS, AND WHY EACH PART IS THERE.
 *
 * Per project-header declaration, by name:
 *   the cursor kind              a struct becoming a union is a change
 *   the canonical type spelling  the compiler's own normalisation
 *   records: ordered fields      name, type, bit width - layout IS published
 *   enums: constants and values  a changed constant moves everything citing it
 *   functions: return + params   the signature
 *   typedefs: the underlying type
 *
 * What it deliberately does not render: any location, any USR containing a
 * path, any declaration outside the project root. Reordering a header must not
 * move a key, which is pattern 02 in 010's table and the reason position is
 * excluded everywhere in this project.
 *
 * Output is one `name<TAB>canonical` line per published declaration, sorted by
 * the caller. Hashing is left to the harness so that a difference can be read
 * rather than only detected.
 */
#include <clang-c/Index.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct ctx {
    const char *root;
    size_t root_len;
    const char *unit;      /* the .c file itself: its own decls are separate */
    FILE *out;
};

static int in_project(const struct ctx *c, CXCursor cur, int *is_unit)
{
    CXFile file;
    unsigned line, col, off;
    clang_getFileLocation(clang_getCursorLocation(cur), &file, &line, &col, &off);
    *is_unit = 0;
    if (!file)
        return 0;
    CXString name = clang_getFileName(file);
    const char *s = clang_getCString(name);
    int ok = 0;
    if (s && c->root_len && strncmp(s, c->root, c->root_len) == 0) {
        ok = 1;
        if (c->unit && strcmp(s, c->unit) == 0)
            *is_unit = 1;
    }
    clang_disposeString(name);
    return ok;
}

static void put(FILE *f, CXString s)
{
    const char *c = clang_getCString(s);
    fputs(c ? c : "?", f);
    clang_disposeString(s);
}

/* Fields of a record, in order. Order matters: 010's pattern 07 reorders a
 * struct's fields and the object bytes move, so a scheme that sorted them
 * would report no change and be wrong in the direction that ships. */
static enum CXChildVisitResult field(CXCursor cur, CXCursor parent,
                                     CXClientData data)
{
    FILE *f = (FILE *)data;
    (void)parent;
    enum CXCursorKind k = clang_getCursorKind(cur);
    if (k == CXCursor_FieldDecl) {
        fputs(" field:", f);
        put(f, clang_getCursorSpelling(cur));
        fputc(':', f);
        put(f, clang_getTypeSpelling(clang_getCanonicalType(clang_getCursorType(cur))));
        int bits = clang_getFieldDeclBitWidth(cur);
        if (bits >= 0)
            fprintf(f, ":bits%d", bits);
    } else if (k == CXCursor_EnumConstantDecl) {
        fputs(" const:", f);
        put(f, clang_getCursorSpelling(cur));
        fprintf(f, ":%lld", clang_getEnumConstantDeclValue(cur));
    }
    return CXChildVisit_Continue;
}

/* A declaration's whole subtree, bodies included.
 *
 * The first version of this rendered signatures only - kind, type, fields,
 * parameters - and the spike in patterns.sh caught it missing FOUR of 010's
 * nine patterns: an inline body changing, an inline body changing its result,
 * a macro's value changing, and a .c file's own body changing. One cause for
 * all four: `interface.rs` renders a declaration's ENTIRE AST subtree, and a
 * signature is not a subtree.
 *
 * An inline function in a header publishes its body, because the body is
 * inlined into every caller. A macro's value is not a declaration at all, but
 * it lands in the expanded body of whoever uses it - which is exactly how the
 * JSON scheme sees it and why it must be rendered here too.
 *
 * `clang_Cursor_Evaluate` is what makes the macro case work: the literal in
 * the expanded body evaluates to the new value, where the source token would
 * still spell the macro's name.
 *
 * No location, no USR, no address: a subtree is rendered by shape and content
 * so that moving a declaration within a header does not move its identity,
 * which is 010's pattern 02.
 */
struct kid_ctx {
    FILE *f;
    int depth;
};

static void render_subtree(CXCursor cur, FILE *f, int depth);

static enum CXChildVisitResult render_kid(CXCursor cur, CXCursor parent,
                                          CXClientData data)
{
    struct kid_ctx *k = (struct kid_ctx *)data;
    (void)parent;
    render_subtree(cur, k->f, k->depth);
    return CXChildVisit_Continue;
}

static void render_subtree(CXCursor cur, FILE *f, int depth)
{
    if (depth > 64)              /* a cycle would hang rather than be wrong */
        return;
    fputc('(', f);
    put(f, clang_getCursorKindSpelling(clang_getCursorKind(cur)));
    CXString sp = clang_getCursorSpelling(cur);
    const char *s = clang_getCString(sp);
    if (s && *s) {
        fputc(' ', f);
        fputs(s, f);
    }
    clang_disposeString(sp);

    CXType t = clang_getCanonicalType(clang_getCursorType(cur));
    if (t.kind != CXType_Invalid) {
        fputc(':', f);
        put(f, clang_getTypeSpelling(t));
    }

    /* The evaluated value, where there is one. This is the macro case: the
     * literal a macro expanded to, not the macro's name. */
    if (clang_isExpression(clang_getCursorKind(cur))) {
        CXEvalResult ev = clang_Cursor_Evaluate(cur);
        if (ev) {
            if (clang_EvalResult_getKind(ev) == CXEval_Int)
                fprintf(f, "=%lld", clang_EvalResult_getAsLongLong(ev));
            else if (clang_EvalResult_getKind(ev) == CXEval_Float)
                fprintf(f, "=%.17g", clang_EvalResult_getAsDouble(ev));
            else if (clang_EvalResult_getKind(ev) == CXEval_StrLiteral) {
                const char *str = clang_EvalResult_getAsStr(ev);
                if (str) fprintf(f, "=\"%s\"", str);
            }
            clang_EvalResult_dispose(ev);
        }
    }

    /* A reference is rendered by the NAME it refers to, never by an id. The
     * JSON scheme does the same for `referencedDecl`, because an id is an
     * address and differs between runs of identical input. */
    CXCursor ref = clang_getCursorReferenced(cur);
    if (!clang_Cursor_isNull(ref) && !clang_equalCursors(ref, cur)) {
        fputs(" ->", f);
        put(f, clang_getCursorSpelling(ref));
    }

    struct kid_ctx kids = {f, depth + 1};
    clang_visitChildren(cur, render_kid, &kids);
    fputc(')', f);
}

static enum CXChildVisitResult top(CXCursor cur, CXCursor parent,
                                   CXClientData data)
{
    struct ctx *c = (struct ctx *)data;
    (void)parent;
    int is_unit = 0;
    if (!in_project(c, cur, &is_unit))
        return CXChildVisit_Continue;

    enum CXCursorKind k = clang_getCursorKind(cur);
    CXString sp = clang_getCursorSpelling(cur);
    const char *name = clang_getCString(sp);

    /* A declaration nothing can name cannot be cited, so it cannot be excluded
     * from anybody's key either. interface.rs refuses outright here; this spike
     * reports it so the harness can count how often it would have to. */
    if (!name || !*name) {
        fprintf(c->out, "%s\t<unnamed %s>\n", is_unit ? "UNIT" : "ANON",
                clang_getCString(clang_getCursorKindSpelling(k)));
        clang_disposeString(sp);
        return CXChildVisit_Continue;
    }

    fprintf(c->out, "%s\t%s\t", is_unit ? "UNIT" : "PUB", name);
    put(c->out, clang_getCursorKindSpelling(k));
    fputc(' ', c->out);
    put(c->out, clang_getTypeSpelling(clang_getCanonicalType(clang_getCursorType(cur))));

    if (k == CXCursor_StructDecl || k == CXCursor_UnionDecl ||
        k == CXCursor_EnumDecl)
        clang_visitChildren(cur, field, c->out);

    if (k == CXCursor_TypedefDecl) {
        fputs(" under:", c->out);
        put(c->out, clang_getTypeSpelling(
                        clang_getCanonicalType(
                            clang_getTypedefDeclUnderlyingType(cur))));
    }

    if (k == CXCursor_FunctionDecl) {
        fputs(" ret:", c->out);
        put(c->out, clang_getTypeSpelling(
                        clang_getCanonicalType(clang_getCursorResultType(cur))));
        int n = clang_Cursor_getNumArguments(cur);
        for (int i = 0; i < n; i++) {
            fputs(" arg:", c->out);
            put(c->out, clang_getTypeSpelling(clang_getCanonicalType(
                            clang_getCursorType(clang_Cursor_getArgument(cur, i)))));
        }
    }

    /* The whole subtree, bodies included. Four of 010's nine patterns were
     * missed without this; see render_subtree. */
    fputc(' ', c->out);
    render_subtree(cur, c->out, 0);

    fputc('\n', c->out);
    clang_disposeString(sp);
    return CXChildVisit_Continue;
}

int main(int argc, char **argv)
{
    if (argc < 4) {
        fprintf(stderr,
                "usage: %s <project-root> <unit.c> <out|-> [clang args...]\n",
                argv[0]);
        return 2;
    }
    struct ctx c;
    c.root = argv[1];
    c.root_len = strlen(argv[1]);
    c.unit = argv[2];
    c.out = strcmp(argv[3], "-") == 0 ? stdout : fopen(argv[3], "w");
    if (!c.out) {
        fprintf(stderr, "cannot write %s\n", argv[3]);
        return 1;
    }

    CXIndex idx = clang_createIndex(0, 0);
    CXTranslationUnit tu = clang_parseTranslationUnit(
        idx, argv[2], (const char *const *)(argv + 4), argc - 4, NULL, 0,
        CXTranslationUnit_None);
    if (!tu) {
        fprintf(stderr, "clang_parseTranslationUnit failed for %s\n", argv[2]);
        return 1;
    }

    /* Unknown is never "unchanged". A parse with errors would publish a
     * shorter list and every comparison built on it would be wrong. */
    unsigned n = clang_getNumDiagnostics(tu), errors = 0;
    for (unsigned i = 0; i < n; i++) {
        CXDiagnostic d = clang_getDiagnostic(tu, i);
        if (clang_getDiagnosticSeverity(d) >= CXDiagnostic_Error) {
            if (!errors) {
                CXString m = clang_formatDiagnostic(d, 0);
                fprintf(stderr, "first error: %s\n", clang_getCString(m));
                clang_disposeString(m);
            }
            errors++;
        }
        clang_disposeDiagnostic(d);
    }
    if (errors) {
        fprintf(stderr, "%u error(s) parsing %s; publishing nothing\n", errors,
                argv[2]);
        return 1;
    }

    clang_visitChildren(clang_getTranslationUnitCursor(tu), top, &c);
    if (c.out != stdout)
        fclose(c.out);
    clang_disposeTranslationUnit(tu);
    clang_disposeIndex(idx);
    return 0;
}
