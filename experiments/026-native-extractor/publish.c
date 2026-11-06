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
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* WHAT PORTING THIS TO WINDOWS ACTUALLY COST, measured in experiment
 * 042: two POSIX functions in this file, and four of libclang's own
 * headers missing from the Windows toolchain. Not a libclang port.
 *
 * `strdup` is POSIX; MSVC's ucrt spells the same function `_strdup` and
 * deprecates the POSIX name.
 */
#ifdef _WIN32
#define strdup _strdup
#endif

/* `open_memstream` is POSIX and has no Windows equivalent at all - there
 * is no fmemopen, no funopen and no way to hand stdio a buffer. It was
 * used for one thing, a FILE* the renderer writes a declaration into, so
 * it is replaced by the buffer it was standing in for. The renderer does
 * three things to that stream - a character, a string, a format - so
 * three functions replace stdio here, and the same code now runs on both
 * platforms rather than one of them going through a file.
 *
 * 042 re-runs 026's consistency and precision gates on Linux after this
 * change, because a renderer that emits one byte differently is a
 * different key.
 */
struct mbuf {
    char *p;
    size_t n;
    size_t cap;
};

/* Always NUL-terminated and never NULL once initialised, because the
 * caller strdup()s it and open_memstream never handed back NULL either. */
static int mroom(struct mbuf *b, size_t extra)
{
    size_t need = b->n + extra + 1;
    if (need <= b->cap)
        return 1;
    size_t cap = b->cap ? b->cap : 256;
    while (cap < need)
        cap *= 2;
    char *q = realloc(b->p, cap);
    if (!q)
        return 0;
    b->p = q;
    b->cap = cap;
    b->p[b->n] = 0;
    return 1;
}

static void mputc(struct mbuf *b, char c)
{
    if (!mroom(b, 1))
        return;
    b->p[b->n++] = c;
    b->p[b->n] = 0;
}

static void mputs(struct mbuf *b, const char *s)
{
    size_t len = strlen(s);
    if (!mroom(b, len))
        return;
    memcpy(b->p + b->n, s, len + 1);
    b->n += len;
}

static void mprintf(struct mbuf *b, const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    char tmp[256];
    int k = vsnprintf(tmp, sizeof tmp, fmt, ap);
    va_end(ap);
    if (k < 0)
        return;
    if ((size_t)k < sizeof tmp) {
        mputs(b, tmp);
        return;
    }
    /* A string literal longer than the scratch buffer. Render it rather
     * than truncate it: a truncated key is a key that cannot tell two
     * declarations apart. */
    if (!mroom(b, (size_t)k))
        return;
    va_start(ap, fmt);
    vsnprintf(b->p + b->n, (size_t)k + 1, fmt, ap);
    va_end(ap);
    b->n += (size_t)k;
}

/* ------------------------------------------------------------------ string set */

/* Insertion-ordered, with an open-addressed index for membership.
 *
 * THE ORDER IS NOT AN IMPLEMENTATION DETAIL, so the array stays and the index
 * sits beside it. `names` is iterated to fold one rendered body under every
 * published name, and the order declarations are first created in is the order
 * rows are emitted. A set that reordered would publish the same key under a
 * different layout and every catalogue entry would move for nothing.
 *
 * WHY IT CHANGED. The previous version said: "Linear, because the fixture this
 * is validated on has 30 published rows and correctness comes before the data
 * structure. On libuv's 748 it is still trivial." It was not trivial.
 * [030](../030-publish-cost/RESULT.md) measured `publish - extract` - this
 * file's work, with the parse taken out - at 45-62% of a whole derivation,
 * because `sadd` called `shas` once per word of every canonical type spelling
 * and `shas` scanned every name already held.
 *
 * Load factor is kept at or below one half, which is what makes linear probing
 * behave. The index is rebuilt before an insert that would breach it, never
 * after, so a failed allocation cannot leave a member absent from the index.
 */
struct strset {
    char **v;
    size_t n, cap;
    size_t *idx;          /* idx[h] = slot + 1; 0 is empty */
    size_t mask;          /* idx holds mask + 1 slots, a power of two */
};

static size_t fnv1a(const char *s)
{
    size_t h = (size_t)0xcbf29ce484222325ULL;
    while (*s) {
        h ^= (unsigned char)*s++;
        h *= (size_t)0x100000001b3ULL;
    }
    return h;
}

static void sfree(struct strset *s)
{
    for (size_t i = 0; i < s->n; i++)
        free(s->v[i]);
    free(s->v);
    free(s->idx);
    s->v = NULL;
    s->idx = NULL;
    s->n = s->cap = s->mask = 0;
}

/* Where k is, or where it would go. *found is the slot + 1, or 0. */
static size_t sprobe(const struct strset *s, const char *k, size_t *found)
{
    size_t h = fnv1a(k) & s->mask;
    for (;;) {
        size_t e = s->idx[h];
        if (e == 0) {
            *found = 0;
            return h;
        }
        if (strcmp(s->v[e - 1], k) == 0) {
            *found = e;
            return h;
        }
        h = (h + 1) & s->mask;
    }
}

static int sreindex(struct strset *s, size_t want)
{
    size_t cap = 16;
    while (cap < want * 2)
        cap *= 2;
    size_t *idx = calloc(cap, sizeof *idx);
    if (!idx)
        return 0;
    free(s->idx);
    s->idx = idx;
    s->mask = cap - 1;
    for (size_t i = 0; i < s->n; i++) {
        size_t h = fnv1a(s->v[i]) & s->mask;
        while (s->idx[h])
            h = (h + 1) & s->mask;
        s->idx[h] = i + 1;
    }
    return 1;
}

static int shas(const struct strset *s, const char *k)
{
    if (!s->idx || !k)
        return 0;
    size_t found;
    sprobe(s, k, &found);
    return found != 0;
}

static int sadd(struct strset *s, const char *k)
{
    if (!k || !*k)
        return 0;
    if ((s->n + 1) * 2 > s->mask + 1 && !sreindex(s, s->n + 1))
        return 0;
    size_t found, h = sprobe(s, k, &found);
    if (found)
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
    s->idx[h] = s->n;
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
    struct mbuf *f;
    struct strset *mentions;
    int depth;
};

static void render_subtree(CXCursor cur, struct render_ctx *rc);

/* The literal as the source spells it, used where libclang will not say.
 *
 * This is not a position: a token's SPELLING is text, and two identical
 * literals in different files spell the same. Inside a macro expansion
 * the extent spells the macro's name rather than its value, so a wide
 * string macro whose value changes reaches a unit the way interface.rs
 * already makes every macro reach one - through the name in the mentions
 * set and the macro's own published row, not through this literal.
 */
/* Does this expression contain a string literal that is not one byte per
 * character?
 *
 * Asked before clang_Cursor_Evaluate and not after, because 042 measured
 * where the abort is: `clang_Cursor_Evaluate` itself, on the implicit
 * cast around L"ab", in a four-line translation unit. The probe is a
 * bounded walk of one expression rather than a parse, and expressions in
 * declarations are small.
 */
static int wide_literal(CXCursor c)
{
    if (clang_getCursorKind(c) != CXCursor_StringLiteral)
        return 0;
    CXType et = clang_getArrayElementType(
        clang_getCanonicalType(clang_getCursorType(c)));
    /* A negative size is libclang refusing to answer, and a literal whose
     * width cannot be established is exactly the one not to evaluate. */
    return clang_Type_getSizeOf(et) != 1;
}

static enum CXChildVisitResult wide_probe(CXCursor c, CXCursor p,
                                          CXClientData data)
{
    (void)p;
    int *found = (int *)data;
    if (wide_literal(c)) {
        *found = 1;
        return CXChildVisit_Break;
    }
    return CXChildVisit_Recurse;
}

static int has_wide_literal(CXCursor cur)
{
    int found = wide_literal(cur);
    if (!found)
        clang_visitChildren(cur, wide_probe, &found);
    return found;
}

static void put_tokens(struct mbuf *f, struct strset *m, CXCursor cur)
{
    CXTranslationUnit tu = clang_Cursor_getTranslationUnit(cur);
    if (!tu)
        return;
    CXToken *toks = NULL;
    unsigned n = 0;
    clang_tokenize(tu, clang_getCursorExtent(cur), &toks, &n);
    if (!toks)
        return;
    for (unsigned i = 0; i < n; i++) {
        CXString ts = clang_getTokenSpelling(tu, toks[i]);
        const char *c = clang_getCString(ts);
        if (c) {
            if (f)
                mputs(f, c);
            if (m)
                add_words(m, c);
        }
        clang_disposeString(ts);
    }
    clang_disposeTokens(tu, toks, n);
}

static enum CXChildVisitResult render_kid(CXCursor cur, CXCursor parent,
                                          CXClientData data)
{
    struct render_ctx *rc = (struct render_ctx *)data;
    (void)parent;
    struct render_ctx kid = {rc->f, rc->mentions, rc->depth + 1};
    render_subtree(cur, &kid);
    return CXChildVisit_Continue;
}

static void put_str(struct mbuf *f, struct strset *m, CXString s)
{
    const char *c = clang_getCString(s);
    if (f)
        mputs(f, c ? c : "?");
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
    struct mbuf *f = rc->f;
    enum CXCursorKind k = clang_getCursorKind(cur);

    if (f)
        mputc(f, '(');
    put_str(f, NULL, clang_getCursorKindSpelling(k));
    put_str(f, rc->mentions, clang_getCursorSpelling(cur));

    CXType t = clang_getCanonicalType(clang_getCursorType(cur));
    if (t.kind != CXType_Invalid) {
        if (f)
            mputc(f, ':');
        /* Through the scrubber: an anonymous type's spelling carries its own
         * source position, and a key must not. */
        CXString ts = clang_getTypeSpelling(t);
        const char *raw = clang_getCString(ts);
        char *copy = raw ? strdup(raw) : NULL;
        if (copy) {
            scrub_positions(copy);
            if (f)
                mputs(f, copy);
            if (rc->mentions)
                add_words(rc->mentions, copy);
            free(copy);
        }
        clang_disposeString(ts);
    }

    if (clang_isExpression(k) && has_wide_literal(cur)) {
        /* The value, from the source, because libclang will not say. */
        if (f) {
            mputc(f, '=');
            put_tokens(f, rc->mentions, cur);
        }
    } else if (clang_isExpression(k)) {
        CXEvalResult ev = clang_Cursor_Evaluate(cur);
        if (ev) {
            CXEvalResultKind ek = clang_EvalResult_getKind(ev);
            if (f && ek == CXEval_Int)
                mprintf(f, "=%lld", clang_EvalResult_getAsLongLong(ev));
            else if (f && ek == CXEval_Float)
                mprintf(f, "=%.17g", clang_EvalResult_getAsDouble(ev));
            else if (f && ek == CXEval_StrLiteral) {
                /* NOT clang_EvalResult_getAsStr unconditionally.
                 *
                 * That function assumes one byte per character, and says
                 * so in an assertion inside libclang itself:
                 *
                 *   (isUnevaluated() || getCharByteWidth() == 1) &&
                 *   "This function is used in places that assume strings
                 *    use char"
                 *
                 * Experiment 042 found it the first time this extractor
                 * was pointed at a Windows translation unit: windows.h
                 * is full of L"..." literals, the assertion fires, and an
                 * asserts-enabled libclang aborts the process. A release
                 * build does not abort - it reads a UTF-16 buffer as
                 * bytes, which is worse, because a key would be built out
                 * of it. Linux never reached this because libuv's
                 * POSIX headers have no wide literals.
                 *
                 * So the width is asked before the question: one byte per
                 * character and libclang answers; anything else and the
                 * literal is rendered from its own tokens.
                 */
                CXType et = clang_getArrayElementType(
                    clang_getCursorType(cur));
                long long w = clang_Type_getSizeOf(et);
                mputc(f, '=');
                if (w == 1) {
                    const char *str = clang_EvalResult_getAsStr(ev);
                    if (str)
                        mprintf(f, "\"%s\"", str);
                } else {
                    put_tokens(f, rc->mentions, cur);
                }
            }
            clang_EvalResult_dispose(ev);
        }
    }

    /* A reference by NAME, never by id: an id is an address and differs
     * between runs of identical input. */
    CXCursor ref = clang_getCursorReferenced(cur);
    if (!clang_Cursor_isNull(ref) && !clang_equalCursors(ref, cur)) {
        if (f)
            mputs(f, "->");
        put_str(f, rc->mentions, clang_getCursorSpelling(ref));
    }

    clang_visitChildren(cur, render_kid, rc);
    if (f)
        mputc(f, ')');
}

/* ------------------------------------------------------------------ owners */

/* Which anonymous tags a typedef names, by the compiler's own say.
 *
 * `typedef union { ... } uv_cond_t;` is two declarations: an unnamed UnionDecl
 * and the TypedefDecl that names it. Pairing them by POSITION would be a parser
 * of our own, which is principle 4's mistake. In the JSON scheme clang states
 * the relation as `ownedTagDecl`; here it is `clang_getTypeDeclaration` on the
 * typedef's underlying type, which is the same statement from the same source.
 *
 * Only tags with no name of their own are collected. `typedef struct pair
 * { ... } pair_t;` names its tag, so the tag publishes `pair` and the typedef
 * publishes `pair_t`, exactly as without this.
 */
struct owners {
    CXCursor *tag;
    char **name;
    size_t n, cap;
};

static void owners_add(struct owners *o, CXCursor tag, const char *name)
{
    if (o->n == o->cap) {
        size_t cap = o->cap ? o->cap * 2 : 32;
        CXCursor *t = realloc(o->tag, cap * sizeof *t);
        char **nm = realloc(o->name, cap * sizeof *nm);
        if (!t || !nm) {
            free(t);
            free(nm);
            return;
        }
        o->tag = t;
        o->name = nm;
        o->cap = cap;
    }
    o->tag[o->n] = tag;
    o->name[o->n] = strdup(name);
    o->n++;
}

static const char *owners_find(const struct owners *o, CXCursor tag)
{
    for (size_t i = 0; i < o->n; i++)
        if (clang_equalCursors(o->tag[i], tag))
            return o->name[i];
    return NULL;
}

static enum CXChildVisitResult collect_owners(CXCursor cur, CXCursor parent,
                                              CXClientData data)
{
    struct owners *o = (struct owners *)data;
    (void)parent;
    if (clang_getCursorKind(cur) != CXCursor_TypedefDecl)
        return CXChildVisit_Continue;
    CXString tn = clang_getCursorSpelling(cur);
    const char *name = clang_getCString(tn);
    if (name && *name) {
        CXType under = clang_getTypedefDeclUnderlyingType(cur);
        CXCursor tag = clang_getTypeDeclaration(under);
        if (!clang_Cursor_isNull(tag)) {
            CXString ts = clang_getCursorSpelling(tag);
            const char *tags = clang_getCString(ts);
            if (!tags || !*tags)        /* no name of its own */
                owners_add(o, tag, name);
            clang_disposeString(ts);
        }
    }
    clang_disposeString(tn);
    return CXChildVisit_Continue;
}

/* Every name a unit could write to reach this declaration.
 *
 * Empty means uncitable, which is a refusal rather than a declaration quietly
 * left out of everybody's key - because one nobody can cite is one nobody can
 * be excluded from, and that is a silent wrong answer waiting.
 *
 * An enum is reached through its CONSTANTS and essentially never through its
 * tag: a unit writes `UV_HANDLE_CLOSING`, and the enum's own name appears
 * nowhere in it. 017 found that as a shipped silent failure - the enum was
 * published, nobody cited it, and changing a constant moved no key while the
 * object bytes changed. So the constants are published names whether the enum
 * has a tag or not.
 *
 * Sorted and deduplicated, so the set is a property of the declaration rather
 * than of the order the cursor API hands things over.
 */
static enum CXChildVisitResult collect_enumerators(CXCursor cur,
                                                   CXCursor parent,
                                                   CXClientData data)
{
    struct strset *out = (struct strset *)data;
    (void)parent;
    if (clang_getCursorKind(cur) == CXCursor_EnumConstantDecl) {
        CXString s = clang_getCursorSpelling(cur);
        sadd(out, clang_getCString(s));
        clang_disposeString(s);
    }
    return CXChildVisit_Continue;
}

static void publish_names(CXCursor cur, const struct owners *o,
                          struct strset *out)
{
    CXString sp = clang_getCursorSpelling(cur);
    const char *name = clang_getCString(sp);
    if (name && *name)
        sadd(out, name);
    else {
        const char *owner = owners_find(o, cur);
        if (owner)
            sadd(out, owner);
    }
    clang_disposeString(sp);

    if (clang_getCursorKind(cur) == CXCursor_EnumDecl)
        clang_visitChildren(cur, collect_enumerators, out);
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
    struct owners owners;
    char *refused;        /* the first uncitable declaration, if any */
    size_t *didx;         /* declarations by (name, is_unit); slot + 1 */
    size_t dmask;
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

/* Declarations by (name, is_unit), for the same reason as the string set.
 *
 * `top` found a declaration by scanning every one already pushed, once per
 * published name; `use_set` did the same to find the declaration a mention
 * names, once per mention per pass of a fixpoint loop. libuv publishes 748.
 *
 * Keyed on the PAIR because one name can be both a unit's own declaration and
 * a published one, and those are two rows that must not fold together.
 * Indices, not pointers, because `push` reallocates the array.
 */
static size_t dhash(const char *name, int is_unit)
{
    return fnv1a(name) ^ (is_unit ? (size_t)0x9e3779b97f4a7c15ULL : 0);
}

static size_t dprobe(struct ctx *c, const char *name, int is_unit,
                     size_t *found)
{
    size_t h = dhash(name, is_unit) & c->dmask;
    for (;;) {
        size_t e = c->didx[h];
        if (e == 0) {
            *found = 0;
            return h;
        }
        if (c->v[e - 1].is_unit == is_unit &&
            strcmp(c->v[e - 1].name, name) == 0) {
            *found = e;
            return h;
        }
        h = (h + 1) & c->dmask;
    }
}

static int dreindex(struct ctx *c, size_t want)
{
    size_t cap = 64;
    while (cap < want * 2)
        cap *= 2;
    size_t *idx = calloc(cap, sizeof *idx);
    if (!idx)
        return 0;
    free(c->didx);
    c->didx = idx;
    c->dmask = cap - 1;
    for (size_t i = 0; i < c->n; i++) {
        size_t h = dhash(c->v[i].name, c->v[i].is_unit) & c->dmask;
        while (c->didx[h])
            h = (h + 1) & c->dmask;
        c->didx[h] = i + 1;
    }
    return 1;
}

static struct decl *dfind(struct ctx *c, const char *name, int is_unit)
{
    if (!c->didx || !name)
        return NULL;
    size_t found;
    dprobe(c, name, is_unit, &found);
    return found ? &c->v[found - 1] : NULL;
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

    /* THE UNIT'S OWN DECLARATIONS NEED NO NAME, AND THAT IS NOT A SHORTCUT.
     *
     * interface.rs puts them straight into one `own_stream` and never calls
     * publish_names on them:
     *
     *     if full == self.source {
     *         self.own_stream.push_str(&canonical(decl)?);
     *         continue;
     *     }
     *
     * A declaration in the .c file is published to nobody - it is hashed
     * wholesale into the unit's own identity - so there is nothing for a
     * dependent to cite and nothing to be excluded from. Only HEADER
     * declarations have to be nameable.
     *
     * This port applied the naming requirement to everything, and libuv
     * refused 5 units over `_Static_assert` in a .c file: `uv-common.h`
     * includes <assert.h>, glibc defines `static_assert`, and the C11 branch of
     * libuv's STATIC_ASSERT expands to a bare unnamed `_Static_assert`. The
     * Windows build takes the same branch; interface.rs never refused it
     * because it never asked.
     */
    struct strset names = {0};
    if (is_unit)
        sadd(&names, "<own>");
    else
        publish_names(cur, &c->owners, &names);

    /* A declaration nothing can name cannot be cited, so it cannot be excluded
     * from anybody's key either - which makes it a silent wrong answer waiting.
     * interface.rs refuses, and so does this now: counting them was a spike's
     * shortcut and left 29 of libuv's declarations out of every key. */
    if (names.n == 0) {
        c->anon++;
        if (!c->refused) {
            CXString ks = clang_getCursorKindSpelling(clang_getCursorKind(cur));
            const char *k = clang_getCString(ks);
            size_t len = strlen(k ? k : "declaration") + 64;
            c->refused = malloc(len);
            if (c->refused)
                snprintf(c->refused, len,
                         "an unnamed %s in a header publishes no name a unit "
                         "could cite", k ? k : "declaration");
            clang_disposeString(ks);
        }
        sfree(&names);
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
    /* Render once, then fold the same body under EVERY name, which is what
     * interface.rs does: `cond_t` gets the tag's body and then the typedef's;
     * every constant of a flag enum gets the whole enum. Imprecise in the
     * direction that costs a rebuild - touch one constant and every constant
     * moves - which is the trade the use-set already makes. */
    struct mbuf mem = {0};
    if (!mroom(&mem, 0)) {
        sfree(&names);
        return CXChildVisit_Break;
    }
    struct strset mentions = {0};
    struct render_ctx rc = {&mem, &mentions, 0};
    render_subtree(cur, &rc);
    char *buf = mem.p;

    for (size_t k = 0; k < names.n; k++) {
        const char *nm = names.v[k];
        struct decl *d = dfind(c, nm, is_unit);
        if (!d) {
            /* Reindex BEFORE probing, so the slot h stays valid across the
             * insert. push() reallocates c->v but never touches the index. */
            if ((c->n + 1) * 2 > c->dmask + 1 && !dreindex(c, c->n + 1))
                break;
            size_t found, h = dprobe(c, nm, is_unit, &found);
            d = push(c);
            if (!d)
                break;
            d->name = strdup(nm);
            if (!d->name) {
                c->n--;      /* never leave a nameless row the index points at */
                break;
            }
            d->is_unit = is_unit;
            c->didx[h] = c->n;
        }
        for (size_t m = 0; m < mentions.n; m++)
            sadd(&d->mentions, mentions.v[m]);
        if (!d->render) {
            d->render = strdup(buf);
        } else {
            size_t a = strlen(d->render), b = strlen(buf);
            char *both = realloc(d->render, a + b + 1);
            if (both) {
                memcpy(both + a, buf, b + 1);
                d->render = both;
            }
        }
    }
    free(buf);
    sfree(&mentions);
    sfree(&names);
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
                if (dfind(c, w, 0))
                    added |= sadd(used, w);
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

    /* Owners first: a declaration's names can depend on a typedef that appears
     * after it, so the relation has to be known before anything is published. */
    clang_visitChildren(clang_getTranslationUnitCursor(tu), collect_owners,
                        &c.owners);
    clang_visitChildren(clang_getTranslationUnitCursor(tu), top, &c);

    if (c.refused) {
        fprintf(stderr, "%s in %s, so it cannot be keyed precisely\n",
                c.refused, c.unit);
        return 1;
    }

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
