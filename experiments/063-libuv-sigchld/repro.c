/* THE FAILING TEST, CUT DOWN AND MADE TO TALK.
 *
 * `spawn_exercise_sigchld_issue` fails in librarian's build of libuv and
 * passes in g++'s, and all the suite says about it is "# timeout". A timeout
 * names nothing: it could be the one good spawn never reporting its exit, any
 * of the hundred bad ones never reporting its close, or `uv_run` not
 * returning when the loop is empty.
 *
 * So this is the same body with every count printed and a watchdog, linked
 * against each archive in turn. Where the two differ is the defect.
 *
 * It spawns /bin/true rather than the test binary's own helper: what is
 * being measured is whether a child's exit is delivered, not how libuv's
 * runner re-invokes itself.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <uv.h>

#define BAD 100

static uv_process_t good;
static uv_process_t bad[BAD];
static int exit_called;
static int close_called;
static int bad_closed;
static uv_timer_t watchdog;

static void on_exit_good(uv_process_t *p, int64_t status, int signal) {
    exit_called++;
    printf("  exit_cb: status=%lld signal=%d\n", (long long)status, signal);
    fflush(stdout);
    uv_close((uv_handle_t *)p, NULL);
    close_called++;
}

static void on_close_bad(uv_handle_t *h) {
    (void)h;
    close_called++;
    bad_closed++;
}

static void on_exit_bad(uv_process_t *p, int64_t status, int signal) {
    (void)p;
    printf("  UNEXPECTED exit_cb on a bad spawn: status=%lld signal=%d\n",
           (long long)status, signal);
    fflush(stdout);
}

/* The loop is given a deadline of its own, so a hang prints the counts it
 * reached instead of being killed from outside with nothing to show. */
static void on_watchdog(uv_timer_t *t) {
    printf("  WATCHDOG at 20s: exit_called=%d close_called=%d bad_closed=%d\n",
           exit_called, close_called, bad_closed);
    fflush(stdout);
    uv_stop(uv_default_loop());
    (void)t;
}

int main(void) {
    uv_loop_t *loop = uv_default_loop();
    uv_process_options_t opts;
    uv_process_options_t dummy;
    char *good_args[2];
    char *bad_args[2];
    int r;
    int i;
    int enoent = 0;
    int eacces = 0;
    int other = 0;

    printf("uv_version_string: %s\n", uv_version_string());

    memset(&opts, 0, sizeof opts);
    good_args[0] = "/bin/true";
    good_args[1] = NULL;
    opts.file = good_args[0];
    opts.args = good_args;
    opts.exit_cb = on_exit_good;

    r = uv_spawn(loop, &good, &opts);
    printf("good spawn: r=%d (%s)\n", r, r ? uv_strerror(r) : "ok");
    fflush(stdout);
    if (r != 0)
        return 2;

    memset(&dummy, 0, sizeof dummy);
    bad_args[0] = "program-that-had-better-not-exist";
    bad_args[1] = NULL;
    dummy.file = bad_args[0];
    dummy.args = bad_args;
    dummy.exit_cb = on_exit_bad;

    for (i = 0; i < BAD; i++) {
        r = uv_spawn(loop, &bad[i], &dummy);
        if (r == UV_ENOENT)
            enoent++;
        else if (r == UV_EACCES)
            eacces++;
        else {
            other++;
            printf("  bad spawn %d: r=%d (%s)\n", i, r, uv_strerror(r));
        }
        uv_close((uv_handle_t *)&bad[i], on_close_bad);
    }
    printf("bad spawns: ENOENT=%d EACCES=%d other=%d\n", enoent, eacces, other);
    fflush(stdout);

    uv_timer_init(loop, &watchdog);
    /* /bin/true reports its exit in milliseconds when this works at all,
     * so five seconds is a deadline and not a race. */
    uv_timer_start(&watchdog, on_watchdog, 5000, 0);
    uv_unref((uv_handle_t *)&watchdog);

    r = uv_run(loop, UV_RUN_DEFAULT);
    printf("uv_run returned %d\n", r);
    printf("exit_called=%d (want 1)  close_called=%d (want 101)\n",
           exit_called, close_called);
    fflush(stdout);

    if (exit_called == 1 && close_called == 101 && r == 0) {
        printf("PASS\n");
        return 0;
    }
    printf("FAIL\n");
    return 1;
}
