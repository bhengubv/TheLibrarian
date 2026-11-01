/* The libclang extraction scheme, with the transitive use-set.
 *
 * WHY THIS IS A SECOND SCHEME AND NOT A PORT.
 *
 * `interface.rs` renders a canonical string from arbitrary fields of clang's
 * AST JSON, with an OMIT list of ten keys dropped because each one was caught
 * by a failed measurement. libclang's C API does not expose arbitrary node
 * fields - it exposes CURSORS: kind, spelling, type, children, referenced
 * cursor. A byte-identical rendering is impossible, so the keys differ and this
 * has to earn its own validation. `patterns.sh` is that validation.
 *
 * TWO THINGS THE CURSOR API GIVES FOR FREE, AND THEY ARE THE TWO THAT COST
 * THIS PROJECT THE MOST.
 *
 * Five of OMIT's ten keys - isUsed, isReferenced, needsImplicit,
 * needsOverloadResolution, and the ids - exist to strip per-unit contamination
 * that made a header's published surface depend on which .c file read it. The
 * cursor API does not expose those flags at all, and a cursor carries no
 * addresses. That whole class of defect is absent by construction rather than
 * by a list of the cases we thought of.
 *
 * And nothing here renders a location, so reordering a header cannot move a
 * key: 010's pattern 02, measured exact.
 *
 * WHAT IT DOES.
 *
 *   1. Walk the top level. Every declaration inside the project root is
 *      rendered - its WHOLE subtree, bodies included - and the identifiers it
 *      mentions are collected.
 *   2. The unit's own declarations are marked. Their identifiers are the seed
 *      of the use-set.
 *   3. Close the use-set transitively: a cited declaration may name another,
 *      and a change to that one reaches this unit through the first. Missing
 *      this is a false negative, which is the failure that ships.
 *   4. Emit the unit's own rows plus only the published rows it cites.
 *
 * `--whole` emits every published row instead, which is conservative by
 * construction - it can waste a rebuild and cannot miss one - and is kept so
 * the experiment can report the use-set's effect rather than only its result.
 *
 * Identifiers are over-approximated from names, including every word in a
 * canonical type spelling. Over-approximation costs a rebuild; the other
 * direction ships a stale artifact. That is the same trade `interface.rs`
 * makes and for the same reason.
 */
#define _GNU_SOURCE
#include <clang-c/Index.h>
#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* ------------------------------------------------------------------ string set */

struct strset {
    char **v;
    size_t n, cap;
};

static void sfree(struct strset *s)
{
    for (size_t i = 0; i < s->n; i++)
        free(s->v[i]);
    free(s->v);
    s->v = NULL;
    s->n = s->cap = 0;
}

static int shas(const struct strset *s, const char *k)
{
    for (size_t i = 0; i < s->n; i++)
        if (strcmp(s->v[i], k) == 0)
            return 1;
    return 0;
}

/* Linear, because the fixture this is validated on has 30 published rows and
 * correctness comes before the data structure. On libuv's 748 it is still
 * trivial; on a tree of thousands it would want a hash and the comment should
 * be read as a known limit rather than an oversight. */
static int sadd(struct strset *s, const char *k)
{
    if (!k || !*k || shas(s, k))
        return 0;
    if (s->n == s->cap) {
        size_t cap = s->cap ? s->cap * 2 : 16;
        char **v = realloc(s->v, cap * sizeof *v);
        if (!v)
            return 0;
        s->v = v;
        s->cap = cap;
    }
    s->v[s->n] = strdup(k);
    if (!s->v[s->n])
        return 0;
    s->n++;
    return 1;
}

/* Strip the source position out of an anonymous type's spelling.
 *
 * clang spells an anonymous member's type with its own location in it:
 *
 *   union (anonymous at /tmp/.../include/uv.h:1523:3)
 *
 * A key holding that depends on where the tree sits on disk and MOVES WHEN A
 * HEADER IS REORDERED, which is the opposite of what this whole project keys
 * on. 017 found exactly this in the JSON scheme - `unused_` inside `uv_cond_t`
 * spelled `struct uv_cond_t::(unnamed at ...win.h:251:3)` - and fixed it by
 * stripping the position while keeping the tag word and the enclosing type.
 * The same treatment here.
 *
 * It was not caught by the nine change patterns because the medium Collection
 * has no anonymous members. Pointing the scheme at libuv found it in one run,
 * which is 010's own restatement for the fifth time: a Collection exercises its
 * author's imagination.
 */
static void scrub_positions(char *s)
{
    static const char *marks[] = {"(anonymous at ", "(unnamed at "};
    for (size_t m = 0; m < 2; m++) {
        const char *mark = marks[m];
        size_t keep = strlen(mark) - 4;   /* "(anonymous" / "(unnamed" */
        char *p;
        while ((p = strstr(s, mark)) != NULL) {
            char *close = strchr(p, ')');
            if (!close)
                break;
            /* "(anonymous at PATH:L:C)" -> "(anonymous)" */
            memmove(p + keep, close, strlen(close) + 1);
            s = p + keep + 1;
        }
    }
}

/* Every identifier-shaped word in a string. A canonical type spelling is a
 * string - "struct rect", "unsigned long" - and the only thing in it to match
 * on is a word. interface.rs matches identifiers the same way and for the same
 * reason. */
static void add_words(struct strset *s, const char *text)
{
    if (!text)
        return;
    const char *p = text;
    while (*p) {
        if (isalpha((unsigned char)*p) || *p == '_') {
            const char *start = p;
            while (*p && (isalnum((unsigned char)*p) || *p == '_'))
                p++;
            size_t len = (size_t)(p - start);
            char *w = malloc(len + 1);
            if (w) {
                memcpy(w, start, len);
                w[len] = 0;
                sadd(s, w);
                free(w);
            }
        } else {
            p++;
        }
    }
}

/* ------------------------------------------------------------------ rendering */

struct render_ctx {
    FILE *f;
    struct strset *mentions;
    int depth;
};

static void render_subtree(CXCursor cur, struct render_ctx *rc);

static enum CXChildVisitResult render_kid(CXCursor cur, CXCursor parent,
                                          CXClientData data)
{
    struct render_ctx *rc = (struct render_ctx *)data;
    (void)parent;
    struct render_ctx kid = {rc->f, rc->mentions, rc->depth + 1};
    render_subtree(cur, &kid);
    return CXChildVisit_Continue;
}

static void put_str(FILE *f, struct strset *m, CXString s)
{
    const char *c = clang_getCString(s);
    if (f)
        fputs(c ? c : "?", f);
    if (m)
        add_words(m, c);
    clang_disposeString(s);
}

/* The whole subtree, bodies included.
 *
 * The first version of this rendered signatures only and missed FOUR of 010's
 * nine patterns: an inline body changing, an inline body changing its result,
 * a macro's value changing, and a .c file's own body changing. One cause for
 * all four - interface.rs renders a declaration's ENTIRE subtree and a
 * signature is not a subtree. An inline function in a header publishes its
 * body, because the body is inlined into every caller; a macro is not a
 * declaration at all, but its value lands in the expanded body of whoever
 * uses it.
 *
 * clang_Cursor_Evaluate is what makes the macro case work: the literal in the
 * expanded body evaluates to the new value, where the source token would still
 * spell the macro's name.
 */
static void render_subtree(CXCursor cur, struct render_ctx *rc)
{
    if (rc->depth > 64)          /* a cycle would hang rather than be wrong */
        return;
    FILE *f = rc->f;
    enum CXCursorKind k = clang_getCursorKind(cur);

    if (f)
        fputc('(', f);
    put_str(f, NULL, clang_getCursorKindSpelling(k));
    put_str(f, rc->mentions, clang_getCursorSpelling(cur));

    CXType t = clang_getCanonicalType(clang_getCursorType(cur));
    if (t.kind != CXType_Invalid) {
        if (f)
            fputc(':', f);
        /* Through the scrubber: an anonymous type's spelling carries its own
         * source position, and a key must not. */
        CXString ts = clang_getTypeSpelling(t);
        const char *raw = clang_getCString(ts);
        char *copy = raw ? strdup(raw) : NULL;
        if (copy) {
            scrub_positions(copy);
            if (f)
                fputs(copy, f);
            if (rc->mentions)
                add_words(rc->mentions, copy);
            free(copy);
        }
        clang_disposeString(ts);
    }

    if (clang_isExpression(k)) {
        CXEvalResult ev = clang_Cursor_Evaluate(cur);
        if (ev) {
            CXEvalResultKind ek = clang_EvalResult_getKind(ev);
            if (f && ek == CXEval_Int)
                fprintf(f, "=%lld", clang_EvalResult_getAsLongLong(ev));
            else if (f && ek == CXEval_Float)
                fprintf(f, "=%.17g", clang_EvalResult_getAsDouble(ev));
            else if (f && ek == CXEval_StrLiteral) {
                const char *str = clang_EvalResult_getAsStr(ev);
                if (str)
                    fprintf(f, "=\"%s\"", str);
            }
            clang_EvalResult_dispose(ev);
        }
    }

    /* A reference by NAME, never by id: an id is an address and differs
     * between runs of identical input. */
    CXCursor ref = clang_getCursorReferenced(cur);
    if (!clang_Cursor_isNull(ref) && !clang_equalCursors(ref, cur)) {
        if (f)
            fputs("->", f);
        put_str(f, rc->mentions, clang_getCursorSpelling(ref));
    }

    clang_visitChildren(cur, render_kid, rc);
    if (f)
        fputc(')', f);
}

/* ------------------------------------------------------------------ declarations */

struct decl {
    char *name;
    char *render;
    struct strset mentions;
    int is_unit;
};

struct ctx {
    const char *root;
    size_t root_len;
    const char *unit;
    struct decl *v;
    size_t n, cap;
    unsigned anon;
};

static struct decl *push(struct ctx *c)
{
    if (c->n == c->cap) {
        size_t cap = c->cap ? c->cap * 2 : 64;
        struct decl *v = realloc(c->v, cap * sizeof *v);
        if (!v)
            return NULL;
        c->v = v;
        c->cap = cap;
    }
    struct decl *d = &c->v[c->n++];
    memset(d, 0, sizeof *d);
    return d;
}

static int in_project(const struct ctx *c, CXCursor cur, int *is_unit)
{
    CXFile file;
    unsigned line, col, off;
    clang_getFileLocation(clang_getCursorLocation(cur), &file, &line, &col,
                          &off);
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

static enum CXChildVisitResult top(CXCursor cur, CXCursor parent,
                                   CXClientData data)
{
    struct ctx *c = (struct ctx *)data;
    (void)parent;
    int is_unit = 0;
    if (!in_project(c, cur, &is_unit))
        return CXChildVisit_Continue;

    CXString sp = clang_getCursorSpelling(cur);
    const char *name = clang_getCString(sp);

    /* A declaration nothing can name cannot be cited, so it cannot be excluded
     * from anybody's key either. interface.rs refuses outright; this counts
     * them so the harness can report how often it would have to. The medium
     * fixture has none, which is exactly why libuv found four defects here. */
    if (!name || !*name) {
        c->anon++;
        clang_disposeString(sp);
        return CXChildVisit_Continue;
    }

    /* FOLD REDECLARATIONS OF ONE NAME, in document order.
     *
     * `struct uv_write_s;` and its later full definition are two declarations
     * of one name, and libuv's headers are full of that shape. Emitting a row
     * per cursor made the consistency gate report 70 of 679 names as rendering
     * two ways - not because units disagreed, but because every unit produced
     * both the forward declaration and the definition.
     *
     * interface.rs says it plainly: "A name can be declared more than once in
     * a header. Fold the redeclarations together rather than letting the last
     * one win." Folding in document order keeps that a property of the header.
     */
    struct decl *d = NULL;
    for (size_t i = 0; i < c->n; i++)
        if (c->v[i].is_unit == is_unit && strcmp(c->v[i].name, name) == 0) {
            d = &c->v[i];
            break;
        }
    if (!d) {
        d = push(c);
        if (!d) {
            clang_disposeString(sp);
            return CXChildVisit_Break;
        }
        d->name = strdup(name);
        d->is_unit = is_unit;
    }
    clang_disposeString(sp);

    char *buf = NULL;
    size_t len = 0;
    FILE *mem = open_memstream(&buf, &len);
    if (!mem)
        return CXChildVisit_Break;
    struct render_ctx rc = {mem, &d->mentions, 0};
    render_subtree(cur, &rc);
    fclose(mem);

    if (!d->render) {
        d->render = buf;
    } else {
        size_t a = strlen(d->render), b = strlen(buf);
        char *both = realloc(d->render, a + b + 1);
        if (both) {
            memcpy(both + a, buf, b + 1);
            d->render = both;
        }
        free(buf);
    }
    return CXChildVisit_Continue;
}

/* ------------------------------------------------------------------ the use-set */

/* Which published declarations this unit cites, closed transitively.
 *
 * Seeded from the identifiers in the unit's OWN declarations, then closed: a
 * cited declaration may name another, and a change to that one reaches this
 * unit through the first. Leaving the closure out is a false negative, and a
 * false negative ships a stale object.
 */
static void use_set(struct ctx *c, struct strset *used)
{
    struct strset seed = {0};
    for (size_t i = 0; i < c->n; i++) {
        if (!c->v[i].is_unit)
            continue;
        add_words(&seed, c->v[i].name);
        for (size_t j = 0; j < c->v[i].mentions.n; j++)
            sadd(&seed, c->v[i].mentions.v[j]);
    }
    for (size_t i = 0; i < c->n; i++)
        if (!c->v[i].is_unit && shas(&seed, c->v[i].name))
            sadd(used, c->v[i].name);

    for (;;) {
        int added = 0;
        for (size_t i = 0; i < c->n; i++) {
            if (c->v[i].is_unit || !shas(used, c->v[i].name))
                continue;
            for (size_t m = 0; m < c->v[i].mentions.n; m++) {
                const char *w = c->v[i].mentions.v[m];
                if (shas(used, w))
                    continue;
                for (size_t j = 0; j < c->n; j++)
                    if (!c->v[j].is_unit && strcmp(c->v[j].name, w) == 0) {
                        added |= sadd(used, w);
                        break;
                    }
            }
        }
        if (!added)
            break;
    }
    sfree(&seed);
}

int main(int argc, char **argv)
{
    int whole = 0, first = 1;
    for (; first < argc; first++) {
        if (strcmp(argv[first], "--whole") == 0)
            whole = 1;
        else
            break;
    }
    if (argc - first < 3) {
        fprintf(stderr,
                "usage: %s [--whole] <project-root> <unit.c> <out|-> "
                "[clang args...]\n", argv[0]);
        return 2;
    }
    struct ctx c = {0};
    c.root = argv[first];
    c.root_len = strlen(argv[first]);
    c.unit = argv[first + 1];
    FILE *out = strcmp(argv[first + 2], "-") == 0
                    ? stdout : fopen(argv[first + 2], "w");
    if (!out) {
        fprintf(stderr, "cannot write %s\n", argv[first + 2]);
        return 1;
    }

    CXIndex idx = clang_createIndex(0, 0);
    CXTranslationUnit tu = clang_parseTranslationUnit(
        idx, c.unit, (const char *const *)(argv + first + 3),
        argc - first - 3, NULL, 0, CXTranslationUnit_None);
    if (!tu) {
        fprintf(stderr, "clang_parseTranslationUnit failed for %s\n", c.unit);
        return 1;
    }

    /* Unknown is never "unchanged". A parse with errors publishes a shorter
     * list, and every comparison built on it would be wrong in the direction
     * that ships. 003 reported a PASS for an input that never compiled by
     * looking for an output file instead of a status. */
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
                c.unit);
        return 1;
    }

    clang_visitChildren(clang_getTranslationUnitCursor(tu), top, &c);

    struct strset used = {0};
    if (!whole)
        use_set(&c, &used);

    for (size_t i = 0; i < c.n; i++) {
        struct decl *d = &c.v[i];
        if (d->is_unit)
            fprintf(out, "UNIT\t%s\t%s\n", d->name, d->render ? d->render : "");
        else if (whole || shas(&used, d->name))
            fprintf(out, "PUB\t%s\t%s\n", d->name, d->render ? d->render : "");
    }
    if (c.anon)
        fprintf(out, "ANON\t%u\tdeclarations with no citable name\n", c.anon);

    if (out != stdout)
        fclose(out);
    clang_disposeTranslationUnit(tu);
    clang_disposeIndex(idx);
    return 0;
}
