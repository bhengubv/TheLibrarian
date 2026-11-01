/* Monotonic wall-clock timing for one child process.
 *
 * WHY THIS EXISTS.
 *
 * Every harness in this repository times with `date +%s%N`, which reads
 * CLOCK_REALTIME. CLOCK_REALTIME STEPS: NTP corrects it, and WSL 2 resyncs it
 * after the host sleeps. 030's first run caught one - a backward step of about
 * two seconds landed inside the loop, `best` takes the minimum of N samples,
 * and the poisoned sample won. The harness printed
 *
 *     fs-poll.c  8KB  109 ms  74 ms  -1976 ms  68%  -1813%  clears
 *
 * A negative duration reported as CLEARING THE BAR. That is a false PASS of the
 * kind this project says is a lie, produced by its own measuring instrument.
 *
 * CLOCK_MONOTONIC cannot step backwards. It can be slewed, which changes a rate
 * by parts per million and not by seconds.
 *
 * AND IT CHECKS THE CHILD'S STATUS, which is the second defect in the same
 * four lines. The shell idiom
 *
 *     t0=$(date +%s%N); "$@" >/dev/null 2>&1; t1=$(date +%s%N)
 *
 * throws the exit status away, so a command that fails instantly measures as a
 * fast one. That is 003's defect - a PASS reported for an input that never
 * compiled - and it has now recurred six times. A failed child is not a fast
 * child, so this prints -1 and exits non-zero rather than a time.
 *
 * Output is one integer line: milliseconds, or -1.
 */
#define _POSIX_C_SOURCE 200809L
#include <stdio.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

int main(int argc, char **argv)
{
    if (argc < 2) {
        fprintf(stderr, "usage: %s <command> [args...]\n", argv[0]);
        return 2;
    }

    struct timespec t0, t1;
    if (clock_gettime(CLOCK_MONOTONIC, &t0) != 0) {
        perror("clock_gettime");
        printf("-1\n");
        return 1;
    }

    pid_t pid = fork();
    if (pid < 0) {
        perror("fork");
        printf("-1\n");
        return 1;
    }
    if (pid == 0) {
        /* The measured program's own output must not reach the timing stream,
         * and must not block on a full pipe either. */
        if (!freopen("/dev/null", "w", stdout))
            _exit(126);
        if (!freopen("/dev/null", "w", stderr))
            _exit(126);
        execvp(argv[1], argv + 1);
        _exit(127);
    }

    int st = 0;
    while (waitpid(pid, &st, 0) < 0)
        ;
    if (clock_gettime(CLOCK_MONOTONIC, &t1) != 0) {
        perror("clock_gettime");
        printf("-1\n");
        return 1;
    }

    if (!WIFEXITED(st) || WEXITSTATUS(st) != 0) {
        fprintf(stderr, "timeit: %s did not exit 0 (raw status %d)\n", argv[1],
                st);
        printf("-1\n");
        return 1;
    }

    double ms = (double)(t1.tv_sec - t0.tv_sec) * 1000.0 +
                (double)(t1.tv_nsec - t0.tv_nsec) / 1e6;
    if (ms < 0) {                    /* cannot happen on a monotonic clock */
        fprintf(stderr, "timeit: negative duration from CLOCK_MONOTONIC\n");
        printf("-1\n");
        return 1;
    }
    printf("%.0f\n", ms);
    return 0;
}
