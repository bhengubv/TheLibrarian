#!/usr/bin/env bash
# The gap probe for 049's figure.
#
# The replay says 85% of the rebuilds a timestamp rule performs are avoidable.
# A figure that good is the shape 048's defect had - it "failed in the
# flattering direction" and nothing in the run complained - so the question
# this asks is the opposite one: **is there a change a dependent CAN see that
# leaves the surface unmoved?** That is the one failure this project cannot
# have, and counting avoided rebuilds cannot detect it.
#
# Each probe mutates one real module and states beforehand what the surface
# must do. A probe whose answer disagrees with its expectation is the finding,
# whichever direction it goes: MUST-MOVE that holds is a missed change;
# MUST-HOLD that moves is waste, which is safe but is the thing being sold.
#
# 032's rule: mutations are written to probe GAPS rather than to pass. Five
# plausible ones found nothing there; two written against the rules found
# sixteen.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN="$ROOT/target/debug/librarian.exe"
FIXTURE=${FIXTURE:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/claude-fixtures/yt-dlp"}
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-049-probes"}
SUBJECT=${SUBJECT:-yt_dlp/downloader/common.py}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }
rm -rf "$WORK"; mkdir -p "$WORK/src" "$WORK/out"
git -C "$FIXTURE" show "HEAD:$SUBJECT" > "$WORK/src/subject.py" 2>/dev/null \
  || { echo "could not read $SUBJECT from $FIXTURE"; exit 1; }

surface() {
  "$BIN" interface "$(cygpath -w "$WORK/src/probe.py")" --language python \
      --module-name probe --out "$(cygpath -w "$WORK/out")" \
      --root "$(cygpath -w "$WORK/src")" --fresh \
      -- python "$(cygpath -w "$ROOT/tools/py-surface.py")" 2>/dev/null \
    | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'
}

cp "$WORK/src/subject.py" "$WORK/src/probe.py"
BASE=$(surface)
[ -n "$BASE" ] || { echo "the baseline itself produced no surface"; exit 1; }

echo
echo "Experiment 049 — the gap probe"
echo "subject   $SUBJECT at HEAD"
echo "baseline  $BASE"
echo

pass=0; fail=0
probe() {
  local want=$1 what=$2; shift 2
  cp "$WORK/src/subject.py" "$WORK/src/probe.py"
  python - "$WORK/src/probe.py" "$@" <<'PY'
import io, sys
path, old, new = sys.argv[1], sys.argv[2], sys.argv[3]
s = io.open(path, encoding="utf-8").read()
if s.count(old) != 1:
    sys.exit("the probe's anchor appears %d times, not once: %r"
             % (s.count(old), old[:60]))
io.open(path, "w", encoding="utf-8", newline="\n").write(s.replace(old, new))
PY
  if [ $? -ne 0 ]; then
    printf '  %-9s %-46s %s\n' "SKIPPED" "$what" "anchor not found"
    fail=$((fail + 1)); return
  fi
  local got
  got=$(surface)
  local verdict
  if [ -z "$got" ]; then
    verdict="refused"
  elif [ "$got" = "$BASE" ]; then
    verdict="held"
  else
    verdict="moved"
  fi
  # A refusal satisfies a MUST-MOVE: the unit is reported changed, which is
  # the safe direction. It does not satisfy a MUST-HOLD.
  if [ "$want" = "move" ] && { [ "$verdict" = "moved" ] || [ "$verdict" = "refused" ]; }; then
    printf '  %-9s %-46s must %s, %s\n' "ok" "$what" "$want" "$verdict"
    pass=$((pass + 1))
  elif [ "$want" = "hold" ] && [ "$verdict" = "held" ]; then
    printf '  %-9s %-46s must %s, %s\n' "ok" "$what" "$want" "$verdict"
    pass=$((pass + 1))
  else
    printf '  %-9s %-46s must %s, %s\n' "FAILED" "$what" "$want" "$verdict"
    fail=$((fail + 1))
  fi
}

# ------------------------------------------------- what a dependent can see
probe move "a public method renamed" \
  "    def add_progress_hook(self" "    def add_progress_hooks(self"
probe move "a public method's parameter renamed" \
  "def add_progress_hook(self, ph):" "def add_progress_hook(self, hook):"
probe move "a public method gains a parameter" \
  "def add_progress_hook(self, ph):" "def add_progress_hook(self, ph, when=None):"
probe move "a public method made private" \
  "    def add_progress_hook(self" "    def _add_progress_hook(self"
probe move "a public method gains a decorator" \
  "    def add_progress_hook(self" "    @staticmethod
    def add_progress_hook(self"
probe move "a new public method appears" \
  "    def add_progress_hook(self, ph):" "    def added_by_a_probe(self, x):
        return x

    def add_progress_hook(self, ph):"
probe move "a class gains a base" \
  "class FileDownloader:" "class FileDownloader(object):"

# ------------------------------------------------- what it cannot
probe hold "a public method's BODY rewritten" \
  "        self._progress_hooks.append(ph)" \
  "        if ph is not None:
            self._progress_hooks.append(ph)"
probe hold "a comment added" \
  "class FileDownloader:" "# a comment written by a probe
class FileDownloader:"
probe hold "a docstring reworded" \
  "    \"\"\"File Downloader class." \
  "    \"\"\"The file downloader class."
probe hold "a private method renamed" \
  "    def _hook_progress(self" "    def _hook_progress_renamed(self"

# ------------------------------------------------- aimed at the known gaps
# The probes above are the plausible ones and they all agree. 032's finding was
# that plausible mutations pass and the ones written against the route's own
# documented exclusions are where something is found. These four are those.
probe move "a class attribute appears" \
  "    params = None" "    params = None
    probe_attr = None"
probe move "a return annotation appears" \
  "    def add_progress_hook(self, ph):" "    def add_progress_hook(self, ph) -> None:"
# py-surface publishes the COUNT of defaults and not their values, on the
# argument that a value is behaviour. In Python that is sound - a default is
# evaluated in the callee, so a caller cannot have baked it in. In C++ it
# would NOT be: a default argument is substituted at the call site.
probe hold "a default VALUE changed" \
  "def report_retry(self, err, count, retries, frag_index=NO_DEFAULT, fatal=True):" \
  "def report_retry(self, err, count, retries, frag_index=NO_DEFAULT, fatal=False):"
# Same argument, same limit: a name is published without its value.
probe hold "a class attribute's VALUE changed" \
  "    params = None" "    params = {}"

echo
printf '  %d of %d probes agreed with their expectation\n' \
  "$pass" "$((pass + fail))"
[ "$fail" -eq 0 ] || echo "  a disagreement is the finding, not a test failure"
rm -f "$WORK/src/probe.py"
