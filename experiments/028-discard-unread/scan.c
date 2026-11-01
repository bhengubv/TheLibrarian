/* Experiment 028 - what discarding the unread JSON can actually save.
 *
 * Plan 5 item B proposes streaming the AST dump and discarding the ~90% of
 * declarations that are not the project's, instead of building them and
 * throwing them away. 021 priced it at 161-209% of a compile - still a loss -
 * and that arithmetic has since been wrong three times, so the figure is not
 * evidence either way.
 *
 * THE THING THAT BOUNDS IT, AND IT IS NOT THE 90%.
 *
 * A streaming parser still has to READ AND SCAN every byte of the dump to find
 * where each top-level declaration ends. What it saves is BUILDING the nodes it
 * discards - the allocation, the string copies, the tree - not the reading. So
 * item B's ceiling is the build cost, and its floor is the scan cost, and the
 * difference between them is the whole prize.
 *
 * This measures both over a real dump:
 *
 *   SCAN    read the bytes, track brace depth, count top-level declarations,
 *           allocate nothing. This is what a streaming parser must still pay.
 *   BUILD   the same walk, plus the allocation a parser does per node: a
 *           string copy for every key and string value. Deliberately a
 *           simplified model and labelled as one.
 *
 * WHAT THIS IS NOT. It is not a measurement of `src/json.rs`, which is Rust and
 * is the parser that would actually change. The absolute numbers do not carry
 * across languages. What carries is the RATIO of scanning to building, because
 * both parsers must scan the same bytes and both allocate per node, and that
 * ratio is what says whether item B can move the figure at all.
 */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static double now_ms(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000.0 + t.tv_nsec / 1e6;
}

/* Scan only: find top-level declarations by depth, build nothing.
 *
 * A streaming parser cannot do less than this: to skip a subtree it must find
 * the end of it, and finding the end means looking at every byte in between.
 * Strings are tracked because a brace inside a string literal is not a brace,
 * and getting that wrong would make the scan both faster and wrong. */
static long scan(const char *buf, size_t len, long *top)
{
    long depth = 0, tops = 0, nodes = 0;
    int in_str = 0, esc = 0;
    for (size_t i = 0; i < len; i++) {
        char c = buf[i];
        if (in_str) {
            if (esc)          esc = 0;
            else if (c == 92) esc = 1;      /* backslash */
            else if (c == '"') in_str = 0;
            continue;
        }
        if (c == '"') { in_str = 1; continue; }
        if (c == '{') {
            depth++;
            nodes++;
            if (depth == 3) tops++;   /* tu -> "inner" array -> a declaration */
        } else if (c == '}') {
            depth--;
        }
    }
    *top = tops;
    return nodes;
}

/* The same scan, plus the allocation a parser pays per node: one copy for each
 * key and each string value. Simplified - a real parser also builds maps and
 * vectors - so this is a floor on the build cost, not the whole of it, and the
 * result says so. */
static long build(const char *buf, size_t len, long *top)
{
    long depth = 0, tops = 0, nodes = 0, allocs = 0;
    int in_str = 0, esc = 0;
    size_t str_start = 0;
    char *sink = NULL;
    for (size_t i = 0; i < len; i++) {
        char c = buf[i];
        if (in_str) {
            if (esc)          esc = 0;
            else if (c == 92) esc = 1;
            else if (c == '"') {
                in_str = 0;
                size_t n = i - str_start;
                char *s = malloc(n + 1);
                if (s) {
                    memcpy(s, buf + str_start, n);
                    s[n] = 0;
                    /* Kept briefly so the optimiser cannot drop the copy, then
                     * freed: a parser holds these, and holding all of them
                     * would measure the allocator running out rather than the
                     * cost per node. */
                    free(sink);
                    sink = s;
                    allocs++;
                }
            }
            continue;
        }
        if (c == '"') { in_str = 1; str_start = i + 1; continue; }
        if (c == '{') {
            depth++;
            nodes++;
            if (depth == 3) tops++;
        } else if (c == '}') {
            depth--;
        }
    }
    free(sink);
    *top = tops;
    fprintf(stderr, "  (build allocated %ld strings)\n", allocs);
    return nodes;
}

int main(int argc, char **argv)
{
    if (argc < 2) {
        fprintf(stderr, "usage: %s <ast.json> [runs]\n", argv[0]);
        return 2;
    }
    int runs = argc > 2 ? atoi(argv[2]) : 5;
    if (runs < 1) runs = 1;

    FILE *f = fopen(argv[1], "rb");
    if (!f) { fprintf(stderr, "cannot read %s\n", argv[1]); return 1; }
    fseek(f, 0, SEEK_END);
    long len = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *buf = malloc((size_t)len + 1);
    if (!buf) { fprintf(stderr, "cannot hold %ld bytes\n", len); return 1; }
    if (fread(buf, 1, (size_t)len, f) != (size_t)len) {
        fprintf(stderr, "short read\n");
        return 1;
    }
    fclose(f);
    buf[len] = 0;

    /* Read from memory, both arms, so neither measures the filesystem. */
    double s_best = 1e18, b_best = 1e18;
    long s_nodes = 0, b_nodes = 0, s_top = 0, b_top = 0;
    for (int i = 0; i < runs; i++) {
        /* Alternating, because a sequential block on this machine measures
         * thermal drift and prints it as a result - 025, twice. */
        double t0 = now_ms();
        s_nodes = scan(buf, (size_t)len, &s_top);
        double t1 = now_ms();
        if (t1 - t0 < s_best) s_best = t1 - t0;

        t0 = now_ms();
        b_nodes = build(buf, (size_t)len, &b_top);
        t1 = now_ms();
        if (t1 - t0 < b_best) b_best = t1 - t0;
    }

    /* The two arms must agree about the document, or they are not two
     * measurements of one thing. */
    if (s_nodes != b_nodes || s_top != b_top) {
        fprintf(stderr, "the two arms disagree: scan saw %ld nodes / %ld top, "
                        "build saw %ld / %ld\n", s_nodes, s_top, b_nodes, b_top);
        return 1;
    }

    printf("  bytes                 %.1f MB\n", len / 1048576.0);
    printf("  objects               %ld\n", s_nodes);
    printf("  top-level decls       %ld\n", s_top);
    printf("  scan only             %.0f ms   (a streaming parser must pay this)\n",
           s_best);
    printf("  scan + per-node alloc %.0f ms   (a floor on the build cost)\n",
           b_best);
    if (b_best > 0)
        printf("  the scan is           %.0f%% of it, so discarding can remove "
               "at most %.0f%%\n", s_best / b_best * 100,
               (1.0 - s_best / b_best) * 100);
    free(buf);
    return 0;
}
