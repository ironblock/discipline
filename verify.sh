#!/usr/bin/env bash
#
# The repository's checks. CI runs the default set, one package's share per
# job (.github/check-owners.tsv).
#
#   verify.sh                 run the default checks: CI's (DEFAULT_CHECKS, #506)
#   verify.sh --only CHECK    run one check (repeatable)
#   verify.sh --only test --scope SPEC   narrow the test check
#   verify.sh --only history --range A..B   scan an explicit range, to repro
#   verify.sh --list          name the checks, in order
#   verify.sh --site DIR      check a built site as Pages would serve it (#32): check_site
#
# Bind to real exit codes. No `cmd | tee`, no `cmd | grep`, nothing that puts
# a pipeline's status where a command's status belongs. Every check runs with
# its own streams and its status is captured directly.
#
# Exit 0 if every check passed, 1 if any failed, 2 if the script was misused.

set -euo pipefail

readonly EXIT_FAIL=1
readonly EXIT_MISUSE=2

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
readonly ROOT

readonly CHECKS=(fmt clippy test regimen scenarios hygiene pages exercise history)
# What runs with no arguments, and what CI runs (.github/check-owners.tsv;
# keep the two together): every check.
readonly DEFAULT_CHECKS=("${CHECKS[@]}")

FAILED=()

# --------------------------------------------------------------------------
# checks
# --------------------------------------------------------------------------

check_fmt() { cargo fmt --all --check; }

check_clippy() { cargo clippy --workspace --all-targets -- -D warnings; }

# What `--scope` narrows the `test` check to: which test binaries are built,
# and which tests inside them run. Empty means the whole workspace, which is
# what a contributor gets and what CI's package job runs.
#
# For a quick run by hand. The saving is mostly in the BINARIES NOT BUILT --
# a change to the library does not need tests/cli.rs and tests/conformance.rs
# linked -- and only secondarily in the tests not run.
#
# A flag rather than an environment variable, deliberately. An environment
# variable is inherited by everything started under it, so a scope exported
# once in CI would narrow every `test` run beneath it, silently and for good;
# a gate that runs less than it says is the failure this repository exists to
# refuse. A flag is on the command line of the one process that carries it.
VERIFY_TEST_SCOPE=""
VERIFY_SCOPE=""
VERIFY_SCOPE_GIVEN=""

# SPEC is TARGET or TARGET/FILTER.
#   lib            the library's own tests
#   bins           the binaries' tests
#   test:NAME      the integration target tests/NAME.rs
#   all            the whole workspace, for a fault no one target catches
# FILTER is passed to the test harness, so it is a substring of a test's path.
#
# Sets SCOPE_ARGS (cargo's, selecting targets) and SCOPE_FILTER (the test
# harness's). Kept apart because they go on opposite sides of `--`, and the
# control below needs to put `--list` there too: one flat list would spell
# `-- FILTER -- --list`, which the harness reads as two filters.
#
# Returns 1 if the spec is not one of those, because a spec nobody recognises
# must not quietly become "everything" -- that is the shape of a filter which
# has silently stopped filtering.
SCOPE_ARGS=()
SCOPE_FILTER=""
scope_args() {
  local spec="$1" target
  SCOPE_FILTER=""
  case "$spec" in
    */*) target="${spec%%/*}"; SCOPE_FILTER="${spec#*/}" ;;
    *)   target="$spec" ;;
  esac
  case "$target" in
    lib)    SCOPE_ARGS=(--lib) ;;
    bins)   SCOPE_ARGS=(--bins) ;;
    all)    SCOPE_ARGS=() ;;
    test:*) SCOPE_ARGS=(--test "${target#test:}") ;;
    *) return 1 ;;
  esac
  return 0
}

# `--no-fail-fast` because cargo otherwise stops at the first test binary that
# fails, and the failures it then never prints are the ones a reader needs: a
# broken unit test in the library would hide every conformance failure behind
# it.
check_test() {
  # SCOPE_ARGS and SCOPE_FILTER are set once, by the argument parser, and are
  # empty when no scope was given. Deriving them again here would put a
  # SECOND reader on the spelling -- and it also put the refusal in the wrong
  # place: a check that returns EXIT_MISUSE still leaves the script exiting
  # EXIT_FAIL, because a failed check is a failed check. A misused flag is not
  # a failed gate, and this repository already seeds a fault for exactly that
  # confusion one layer down, in the diet CLI.
  local -a args=(--workspace --no-fail-fast ${SCOPE_ARGS+"${SCOPE_ARGS[@]}"})

  # THE SELECTED-COUNT CONTROL.
  #
  # `cargo test` with a filter that matches no test prints `running 0 tests`
  # and EXITS 0. So a scope with a typo in it, or one left behind after the
  # module it named was renamed, is a check that ran nothing and passed --
  # which is the whole failure this repository refuses, arriving through the
  # door that was opened to make the gate faster.
  #
  # So the scope is asked what it selects BEFORE anything runs. `--list` is
  # the harness's own answer to that question rather than a count scraped out
  # of a run's output, and asking first means a bad scope is refused without
  # running a single test.
  #
  # This runs unscoped too. An unscoped workspace run cannot select nothing
  # today, but "cannot today" is how a guard becomes decoration; the cost is
  # one cargo invocation against an already-built tree.
  local listing rc=0
  listing="$(cargo test "${args[@]}" -- --list ${SCOPE_FILTER:+"$SCOPE_FILTER"} 2>&1)" || rc=$?
  if [ "$rc" -ne 0 ]; then
    # Not the control's failure: the tree did not build, or the target does
    # not exist. Hand back what cargo said, and its status.
    printf '%s\n' "$listing"
    return "$rc"
  fi
  local selected=0
  selected="$(grep -c ': test$' <<< "$listing")" || selected=0
  if [ "$selected" -eq 0 ]; then
    printf 'verify: the test scope %s selected no tests, and a check of nothing is not a pass\n' \
      "${VERIFY_TEST_SCOPE:-<the whole workspace>}" >&2
    return "$EXIT_FAIL"
  fi
  printf 'test scope: %s (%d test(s) selected)\n' \
    "${VERIFY_TEST_SCOPE:-the whole workspace}" "$selected"

  cargo test "${args[@]}" ${SCOPE_FILTER:+-- "$SCOPE_FILTER"}
}

# Build the one binary the `regimen` check dispatches to.
build_diet() {
  cargo build --quiet -p discipline-diet --bin diet || {
    local build_rc=$?
    echo "verify: the diet binary did not build (exit ${build_rc})" >&2
    return "$build_rc"
  }
}

# Every scenario under diet/scenarios/ (#760), run on the canned scenario
# substrate by `diet-drive scenario`: each step as written, every
# expectation met, every request answered by a reply the scenario wrote --
# then assembled into a scratch run directory by scripts/assemble-run.py,
# its scrub and checks included, so the hand-off is exercised too. A run of
# zero scenarios fails: a gate that checked nothing is not a pass.
check_scenarios() {
  # `diet` too: the assembler checks the log and the record through it.
  cargo build --quiet -p discipline-diet --bin diet-drive --bin diet || {
    local build_rc=$?
    echo "verify: diet-drive and diet did not build (exit ${build_rc})" >&2
    return "$build_rc"
  }
  local drive="${CARGO_TARGET_DIR:-${ROOT}/target}/debug/diet-drive"
  local scratch rc=0 ran=0 file name out code
  scratch="$(mktemp -d)" || return 2
  for file in diet/scenarios/*.jsonl; do
    [[ -e "$file" ]] || continue
    ran=$((ran + 1))
    name="$(basename "$file" .jsonl)"
    out="${scratch}/${name}"
    code=0
    scripts/in-own-temp.sh "$drive" scenario "$file" --out "$out" > "${scratch}/${name}.json" || code=$?
    if [[ "$code" -eq 0 ]]; then
      echo "  scenario ${name}: passed"
    else
      echo "verify: scenario ${name} failed (exit ${code}): $(cat "${scratch}/${name}.json")" >&2
      rc=1
    fi
  done
  rm -rf -- "${scratch:?}"
  if [[ "$ran" -eq 0 ]]; then
    echo "verify: no scenario under diet/scenarios/ ran" >&2
    return 1
  fi
  # The Lite tasks (#942) run only against the pinned checkout and real
  # browsers, never here; what runs without them does: the scenarios are
  # what their one source writes, the model is told no cause, the process
  # tier's definition holds, and every outcome is reachable.
  local lite
  for lite in "make_scenario.py --check" "check.py --selftest" "grader/process_trap.py --selftest" "grader/first_move.py --selftest" "services/bundle.py --selftest" "services/seal_probe.py --selftest" "outcomes.py --selftest" "ledger.py --selftest"; do
    code=0
    # shellcheck disable=SC2086 # the script and its one flag
    python3 -I diet/scenarios/lite/${lite} || code=$?
    if [[ "$code" -ne 0 ]]; then
      echo "verify: diet/scenarios/lite/${lite} failed (exit ${code})" >&2
      rc=1
    fi
  done
  # The ast-grep tutorial (#971): its fixtures' truth, its grader and its
  # docs-read classifier hold without ast-grep; ref.py, which runs it, does not
  # run here.
  local tut
  for tut in "gen.py --selftest" "check.py --selftest" "docs_reads.py --selftest" "command.py --selftest" "make_scenario.py --check" "pass.py --selftest" "run_pass.py --selftest" "falsify.py --selftest" "analyze.py --selftest" "probe_key.py --selftest"; do
    code=0
    # shellcheck disable=SC2086 # the script and its one flag
    scripts/in-own-temp.sh python3 -I diet/scenarios/ast-grep/${tut} || code=$?
    if [[ "$code" -ne 0 ]]; then
      echo "verify: diet/scenarios/ast-grep/${tut} failed (exit ${code})" >&2
      rc=1
    fi
  done
  # T1's operator browser: `shot` against a fake chrome-devtools that prints
  # what CLI 1.10.1 prints, both the inline and the daemon-saved screenshot.
  code=0
  bash drafts/t1-browser-test.sh || code=$?
  if [[ "$code" -ne 0 ]]; then
    echo "verify: drafts/t1-browser-test.sh failed (exit ${code})" >&2
    rc=1
  fi
  return "$rc"
}

# Every regimen the tree runs must parse as a `regimen` document: the drafts,
# the scenarios' and the drive's.
#
# Through `scripts/resolve-diet.py`, which asks where cargo would have built
# -- CARGO_TARGET_DIR, CARGO_BUILD_TARGET_DIR, then `[build] target-dir` from
# the nearest `.cargo/config.toml` -- so the binary under test is the one
# cargo produced for this tree and never a stale artifact left at
# `target/debug/diet`. Reading only CARGO_TARGET_DIR let this check grade
# every regimen document `ok` through a seventeen-byte shell script, and
# record its SHA-256 as provenance: accurate, and for the wrong artifact.
check_regimen() {
  local rc=0

  # The grammar declares regimen to be a subset of TOML, and that claim is
  # load-bearing: the same regimen.toml is read by this grammar and by
  # tomllib. Check the claim rather than trusting it.
  python3 scripts/check-toml-subset.py || rc=$?

  build_diet || return $?

  # Through the resolver, and the resolver says which binary and what its
  # digest is. Four instruments once banked numbers through a release binary
  # seven days behind its source because their resolver picked the newer of
  # two builds; this one refuses to pick.
  local resolved bin
  resolved="$(python3 scripts/resolve-diet.py)" || {
    echo "verify: the diet binary could not be resolved" >&2
    return 2
  }
  printf '  %s\n' "$resolved"
  bin="$(printf '%s' "$resolved" \
    | python3 -c 'import json,sys; print(json.load(sys.stdin)["path"])')"

  # And the pin is honoured on every run. A DIET_BIN
  # that can be silently ignored is not a pin, and that being a no-op is how
  # the documented way to fix a run to a build stopped working without anyone
  # noticing. Pinned to a COPY, deliberately: pinning the path the resolver
  # would have chosen anyway proves nothing about whether the pin was read.
  local pinned pin_rc=0
  pinned="$(mktemp)" && cp "$bin" "$pinned" && chmod +x "$pinned" || {
    echo "verify: could not stage a pinned copy of ${bin}" >&2
    return 2
  }
  DIET_BIN="$pinned" python3 scripts/resolve-diet.py --expect "$pinned" > /dev/null \
    || pin_rc=$?
  rm -f "$pinned"
  if [ "$pin_rc" -eq 1 ]; then
    echo "verify: DIET_BIN did not pin the binary the resolver used" >&2
    return 1
  elif [ "$pin_rc" -ne 0 ]; then
    echo "verify: the resolver refused the pinned copy (exit ${pin_rc})" >&2
    return "$pin_rc"
  fi

  local seen=0 file
  while IFS= read -r -d '' file; do
    seen=$((seen + 1))
    if "$bin" check-regimen "$file" > /dev/null; then
      printf '  ok  %s\n' "$file"
    else
      printf '  BAD %s\n' "$file"
      rc=1
    fi
  done < <(find drafts diet/scenarios diet/drive -maxdepth 1 -name '*.toml' -print0)

  if [ "$seen" -eq 0 ]; then
    echo "verify: found no regimen under drafts/, diet/scenarios/ or diet/drive/; a check of nothing is not a pass" >&2
    return 2
  fi
  printf '  %d regimen document(s) parsed\n' "$seen"
  return "$rc"
}

# ...and the scanner itself stays honest on the shell a stock Mac runs (#236):
# CI cannot run bash 3.2, so this reads hygiene.sh for what keeps it so.
check_hygiene() {
  python3 scripts/check-hygiene-portable.py &&
    bash scripts/hygiene.sh
}

# The site published to gh-pages is static, and this is what makes that a gate
# rather than a promise: no subresource from another origin, no network call,
# no form, no credential shapes.
check_pages() {
  bash scripts/hygiene.sh --patterns scripts/pages-patterns.tsv --tree pages
}

# Every session the surface places, read by diet's own log reader (ruled on
# #300, 5974717646): a placed log is served-shaped, and two readers that
# never meet drift -- the class that blanked the rehearsal's page (#288).
# What is read is each log's PROJECTION (exercise/src/drive/projection.ts):
# the kinds and keys the format does not have yet, declared there, taken
# out. Run inside check_exercise's subshell, from exercise/.
check_exercise_projections() {
  local dir file out rc=0
  (cd .. && cargo build --locked --quiet -p discipline-diet --bin diet) || return
  dir="$(mktemp -d)" || return 2
  if node scripts/export-projections.mjs "$dir" >/dev/null; then
    for file in "$dir"/*.log; do
      out="$(cd .. && cargo run --locked --quiet -p discipline-diet --bin diet -- check-log "$file")" || {
        printf 'exercise: %s: diet check-log refuses the placed projection: %s\n' "$(basename "$file" .log)" "$out" >&2
        rc=1
      }
    done
  else
    rc=$?
  fi
  rm -rf "${dir:?}"
  return "$rc"
}

# The web surface in exercise/: its typecheck, its lint, and every story as a
# browser test (Vitest runs each Storybook story in Chromium, the plain unit
# tests in Node). It needs Node, at the version exercise/package.json
# declares. The install is frozen to the
# lockfile; the browser is fetched only when the machine does not have it yet,
# and only after the cheap steps pass.
#
# pnpm is the one `packageManager` pins, run as the JavaScript package through
# npx -- never whichever pnpm the host installed (#194). A host's pnpm at any
# other version switches to the pinned one by itself, and pnpm 11's switch,
# whichever build is running, resolves the pinned release with its native
# build (@pnpm/exe) and refuses to run unless this platform's binary is among
# them. pnpm has published none for macOS on Intel after 11.0.4, so on such a
# host the check could not run at all. Through npx the pinned version runs as
# itself and switches to nothing. A pin that cannot be had fails here, first,
# naming the pin.
check_exercise() {
  (
    cd exercise || exit
    local pinned
    # A pin's `+sha512...` suffix, if it ever carries one, is dropped, not checked: npx takes a version only.
    pinned="$(node -p "require('./package.json').packageManager.split('+')[0]")" || exit
    pnpm() { npx --yes "$pinned" "$@"; }
    pnpm --version &&
      pnpm install --frozen-lockfile &&
      pnpm gate &&
      pnpm typecheck &&
      pnpm lint &&
      pnpm exec playwright install chromium &&
      pnpm test &&
      check_exercise_projections &&
      # The published kitchen sink against what diet/scenarios/kitchen-sink.jsonl writes today, lane by lane (#798):
      # it fails on a scenario file the example was not written from, and warns STALE on lane drift (the sink lags).
      node scripts/kitchen-sink.mjs check &&
      python3 scripts/test_admission.py &&
      pnpm build:replay &&
      (cd .. && check_site _site) &&
      node scripts/replay-smoke.mjs ../_site
  )
}

# The published site (#32), DIR as Pages would serve it: two tables over its
# two parts, then the recordings' admissions. The shell -- everything but the
# recordings -- under the Pages table, small and curated. Each recording under
# the table that admitted it (#32, ruling 1; the ruling on #210): the snapshot
# its admission names, scripts/hygiene-admitted-<id>-patterns.tsv and its
# siblings, not the live table, which may have moved on -- so the recordings
# are not scanned under the Pages table, nor rewritten to pass it, nor failed
# by a later table nobody admitted them under. Then each recording against its
# admission (exercise/scripts/admission.py): the recording that was admitted,
# under the snapshot as it was written. Called by check_exercise over the
# build, and by pages.yml over what it is about to publish. A hit names the
# site's own path.
check_site() {
  local site="${1:?check_site: name the site directory}"
  local data="${site}/replay/data" shell log groups patterns hashes rc=0
  local -a payloads
  shell="$(mktemp -d)" || return 2
  log="$(mktemp)" || { rm -rf "$shell"; return 2; }
  if ! { cp -R "${site}/." "${shell}/" && rm -rf "${shell}/replay/data"; }; then
    rm -rf "$shell" "$log"
    return 2
  fi
  bash scripts/hygiene.sh --patterns scripts/pages-patterns.tsv --tree "$shell" > "$log" 2>&1 || rc=$?
  sed "s|${shell}|${site}|g" "$log"
  rm -rf "$shell"
  [ "$rc" -eq 0 ] || { rm -f "$log"; return "$rc"; }
  # Each admitted table, over the recordings it governs, in a box of their own.
  groups="$(python3 exercise/scripts/admission.py tables "$data")" || { rc=$?; rm -f "$log"; return "$rc"; }
  while IFS=$'\t' read -r patterns hashes rest; do
    IFS=$'\t' read -r -a payloads <<< "$rest"
    shell="$(mktemp -d)" || { rm -f "$log"; return 2; }
    cp -- "${payloads[@]}" "$shell/" || { rm -rf "$shell" "$log"; return 2; }
    bash scripts/hygiene.sh --patterns "$patterns" --hashes "$hashes" --tree "$shell" > "$log" 2>&1 || rc=$?
    sed "s|${shell}|${data}|g" "$log"
    rm -rf "$shell"
    [ "$rc" -eq 0 ] || { rm -f "$log"; return "$rc"; }
  done <<< "$groups"
  rm -f "$log"
  python3 exercise/scripts/admission.py verify "$data"
}

# What `--range` hands the history check, and empty unless it was given.
#
# Empty means the script INFERS the range from the event, which is what CI
# gets and what a bare local run gets. The inferred range is `origin/<default>
# ..HEAD`, which is EMPTY on a checkout that matches the trunk -- so a red
# that CI found on a push cannot be replayed locally by the default. A gate
# whose verdict nobody can reproduce is a verdict nobody can check, so the
# range is askable, and only ever explicitly. Ruled 2026-09-14 on #81.
#
# A flag rather than an environment variable, for `--scope`'s reason: a range
# exported once would narrow every history run beneath it, silently.
VERIFY_HISTORY_RANGE=""

# Commit messages, and a pull request's title and body, against the same
# pattern table the file gate uses. A file carrying a forbidden shape can be
# fixed with a commit; a commit message carrying one is permanent.
#
# The MESSAGE, and not the author or committer line. Those are metadata the
# platform publishes on every commit page, and scanning them through a table
# built for content reddened this trunk once for no content at all -- #81.
check_history() {
  python3 scripts/check-history.py \
    ${VERIFY_HISTORY_RANGE:+--range "$VERIFY_HISTORY_RANGE"}
}

# --------------------------------------------------------------------------
# runner
# --------------------------------------------------------------------------

run_check() {
  local name="$1"
  printf '\n=== %s ===\n' "$name"
  local rc=0
  "check_${name}" || rc=$?
  if [ "$rc" -eq 0 ]; then
    printf -- '--- %s: PASS (exit 0)\n' "$name"
  else
    printf -- '--- %s: FAIL (exit %d)\n' "$name" "$rc"
    FAILED+=("${name} (exit ${rc})")
  fi
}

is_check() {
  local candidate="$1" known
  for known in "${CHECKS[@]}"; do
    [ "$known" = "$candidate" ] && return 0
  done
  return 1
}

usage() {
  sed -n '2,/^$/s/^# \{0,1\}//p' "${BASH_SOURCE[0]}"
}

# --------------------------------------------------------------------------
# main
# --------------------------------------------------------------------------

selected=()
SITE_DIR=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --only)
      [ "$#" -ge 2 ] || { echo "verify: --only needs a check name" >&2; exit "$EXIT_MISUSE"; }
      is_check "$2" || {
        echo "verify: no such check '$2'; known checks: ${CHECKS[*]}" >&2
        exit "$EXIT_MISUSE"
      }
      selected+=("$2")
      shift 2
      ;;
    --scope)
      [ "$#" -ge 2 ] || { echo "verify: --scope needs a spec" >&2; exit "$EXIT_MISUSE"; }
      # Read now, graded below once the check it narrows is known.
      VERIFY_SCOPE="$2"
      VERIFY_SCOPE_GIVEN=1
      shift 2
      ;;
    --range)
      [ "$#" -ge 2 ] || { echo "verify: --range needs A..B" >&2; exit "$EXIT_MISUSE"; }
      case "$2" in
        *..*) ;;
        *) echo "verify: --range wants A..B, not '$2'" >&2; exit "$EXIT_MISUSE" ;;
      esac
      VERIFY_HISTORY_RANGE="$2"
      shift 2
      ;;
    --site)
      [ "$#" -ge 2 ] || { echo "verify: --site needs the site's directory" >&2; exit "$EXIT_MISUSE"; }
      # Resolved here, against the directory the caller is in: parsing
      # happens before the `cd "$ROOT"` below.
      case "$2" in
        /*) SITE_DIR="$2" ;;
        *)  SITE_DIR="$(pwd)/$2" ;;
      esac
      shift 2
      ;;
    --list) printf '%s\n' "${CHECKS[@]}"; exit 0 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "verify: unknown argument '$1'" >&2; usage >&2; exit "$EXIT_MISUSE" ;;
  esac
done

cd "$ROOT"

# `--site DIR`: the published site, checked as pages.yml checks it before it
# publishes (#32). Alone: a site check that also ran other checks would be a
# different question answered.
if [ -n "$SITE_DIR" ]; then
  if [ "${#selected[@]}" -ne 0 ] || [ -n "$VERIFY_SCOPE_GIVEN" ] || [ -n "$VERIFY_HISTORY_RANGE" ]; then
    echo "verify: --site checks a site and nothing else" >&2
    exit "$EXIT_MISUSE"
  fi
  [ -d "$SITE_DIR" ] || { echo "verify: --site ${SITE_DIR}: no such directory" >&2; exit "$EXIT_MISUSE"; }
  check_site "$SITE_DIR"
  exit $?
fi

# A scope narrows ONE check, so it may only be given when that check is the
# only one asked for. `verify.sh --scope lib` on its own would otherwise read
# as "run everything" while running a fraction of the tests.
# Graded on "was --scope given", never on its value: an empty `--scope ''`
# -- an unset variable in a caller -- is a spelling nobody defined, and must
# be a misuse rather than silently no scope at all.
if [ -n "$VERIFY_SCOPE_GIVEN" ]; then
  if [ "${#selected[@]}" -ne 1 ]; then
    echo "verify: --scope narrows one check, so it needs exactly --only test" >&2
    exit "$EXIT_MISUSE"
  fi
  case "${selected[0]}" in
    test)
      scope_args "$VERIFY_SCOPE" || {
        echo "verify: --scope '$VERIFY_SCOPE': want lib, bins, all or test:NAME, each" \
             "optionally followed by /FILTER" >&2
        exit "$EXIT_MISUSE"
      }
      VERIFY_TEST_SCOPE="$VERIFY_SCOPE"
      ;;
    *)
      echo "verify: --scope narrows one check, so it needs exactly --only test" >&2
      exit "$EXIT_MISUSE"
      ;;
  esac
fi

# A range narrows ONE check, the same way a scope does, and for a sharper
# reason: `history` INFERS its range when none is given, so a `--range` left
# loose would read as "everything was scanned" over a run in which the other
# checks ignored it.
if [ -n "$VERIFY_HISTORY_RANGE" ] &&
   { [ "${#selected[@]}" -ne 1 ] || [ "${selected[0]-}" != "history" ]; }; then
  echo "verify: --range narrows the history check, so it needs exactly --only history" >&2
  exit "$EXIT_MISUSE"
fi

if [ "${#selected[@]}" -eq 0 ]; then
  selected=("${DEFAULT_CHECKS[@]}")
fi

for name in "${selected[@]}"; do
  run_check "$name"
done

echo
if [ "${#FAILED[@]}" -gt 0 ]; then
  printf 'verify: %d of %d check(s) failed:\n' "${#FAILED[@]}" "${#selected[@]}"
  printf '  - %s\n' "${FAILED[@]}"
  exit "$EXIT_FAIL"
fi
printf 'verify: %d check(s) passed.\n' "${#selected[@]}"
