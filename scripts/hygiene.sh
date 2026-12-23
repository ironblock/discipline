#!/usr/bin/env bash
#
# Genesis hygiene: fail if the tree carries anything that belongs to a private
# environment rather than to this repository.
#
# The patterns live in a table and are the only thing to edit when a new
# forbidden shape shows up. This script owns the mechanics: which files are
# scanned, and the exit code.
#
#   hygiene.sh                   scan every file git tracks or would track
#                                (cached + untracked, minus .gitignore)
#   hygiene.sh --tree DIR        scan every file under DIR instead
#   hygiene.sh --patterns FILE   use a different pattern table
#   hygiene.sh --hashes FILE     use a different digest table
#
# A pattern table FOO-patterns.tsv may carry a sibling FOO-exceptions.tsv --
# see that file's own header. Optional: a table with no sibling has none, and
# behaves exactly as it did before this existed.
#
# CONTENT IS SCANNED AS A READER WOULD SEE IT, not only as it is stored. The
# artefacts this gate exists for arrive JSON-escaped, where a newline is the
# two characters `\` and `n` -- so a token right after one has a literal `n`
# welded to its left and walks past a pattern anchored on a word boundary. So
# every file that carries encoded strings is mirrored, decoded, under a
# temporary directory, and the same table runs over the mirror. A hit there is
# reported as `(decoded)` against the file it came from.
#
# The literals that have no shape are checked here too, by salted digest:
# `scripts/check-hashes.py` runs over the same file list. One gate, so
# `--only hygiene` and `check-history.py` both get both halves.
#
# Exits 0 if nothing matched, 1 if anything did, 2 if the scan itself failed.
# A scan that finds no files to read is an error, not a pass.

set -euo pipefail

readonly EXIT_DIRTY=1
readonly EXIT_BROKEN=2

# How many paths to hand grep at once. Without chunking the scan dies with
# E2BIG on a worktree carrying a normal untracked build tree.
readonly CHUNK=500

# Matched lines can come from a binary file, where a "line" may be megabytes.
readonly MAX_REPORT=200

# --- what this exits with -----------------------------------------------------
# THE SCAN SAYS IT ITSELF: EXIT_BROKEN from here on, EXIT_DIRTY where `dirty`
# finds something, and 0 on the last line. So a scan that stops anywhere else is
# told from a match (#242) and from a clean tree (#236).
#
# $? CANNOT SAY IT. An abort under `set -u` reaches this trap as 0 on bash 3.2
# and as 1 on bash 5, and a command that `set -e` stops at as 1 on both, which is
# EXIT_DIRTY. `check-history.py` read that as a match, and told a person to
# rewrite commits that nothing was wrong with.
#
# ONE trap for every temporary: a second would replace the first and leak it.
verdict="$EXIT_BROKEN"
mirror=""
matchfile=""
datauri=""
cleanup() {
  set +e  # a temporary that will not go is no verdict either
  [ -z "$mirror" ] || rm -rf -- "$mirror"
  [ -z "$matchfile" ] || rm -f -- "$matchfile"
  [ -z "$datauri" ] || rm -rf -- "$datauri"
  exit "$verdict"
}
trap cleanup EXIT

# Something forbidden is there.
dirty() {
  verdict="$EXIT_DIRTY"
  exit "$verdict"
}

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
readonly DEFAULT_PATTERNS="${here}/hygiene-patterns.tsv"
readonly DEFAULT_HASHES="${here}/hygiene-hashes.txt"

tree=""
patterns_file="$DEFAULT_PATTERNS"
hashes_file="$DEFAULT_HASHES"
# `# scan: all` in a table means every file must be scannable text and every
# pattern runs over every file. Splitting text from binary is right for the
# genesis table, whose loose environment heuristics match inside ordinary
# binaries. It is wrong for a small curated surface: a UTF-16 page renders
# perfectly in a browser but encodes ASCII as two bytes, so it both classifies
# as binary AND defeats the patterns byte-wise. Neither scanning it nor
# skipping it is honest, so such a table rejects it instead.
scan_all=false
while [ "$#" -gt 0 ]; do
  case "$1" in
    --patterns)
      [ "$#" -ge 2 ] || { echo "hygiene: --patterns needs a file" >&2; exit "$EXIT_BROKEN"; }
      patterns_file="$2"
      shift 2
      ;;
    --hashes)
      [ "$#" -ge 2 ] || { echo "hygiene: --hashes needs a file" >&2; exit "$EXIT_BROKEN"; }
      hashes_file="$2"
      shift 2
      ;;
    --tree)
      [ "$#" -ge 2 ] || { echo "hygiene: --tree needs a directory" >&2; exit "$EXIT_BROKEN"; }
      tree="$2"
      shift 2
      ;;
    *)
      echo "hygiene: unknown argument '$1'" >&2
      exit "$EXIT_BROKEN"
      ;;
  esac
done

[ -f "$patterns_file" ] || {
  echo "hygiene: no pattern file at $patterns_file" >&2
  exit "$EXIT_BROKEN"
}

# The sibling exceptions file, by name, and only for a table spelled the
# expected way -- a caller naming some other file gets no exceptions rather
# than one derived from a guess at what it meant.
exceptions_file=""
case "$patterns_file" in
  *-patterns.tsv) exceptions_file="${patterns_file%-patterns.tsv}-exceptions.tsv" ;;
esac

# The declared exception regex for pattern LABEL, or nothing if it has none.
# Read fresh per call rather than cached in an associative array: this script
# targets plain POSIX-ish bash rather than bash 4's associative arrays, and
# the file is small and read once per PATTERN, not once per hit.
exception_for() {
  local want="$1" ex_label ex_regex
  [ -n "$exceptions_file" ] && [ -f "$exceptions_file" ] || return 0
  while IFS=$'\t' read -r ex_label ex_regex || [ -n "${ex_label:-}" ]; do
    case "$ex_label" in ''|\#*) continue ;; esac
    if [ "$ex_label" = "$want" ] && [ -n "${ex_regex:-}" ]; then
      printf '%s' "$ex_regex"
      return 0
    fi
  done < "$exceptions_file"
}

if grep -qE '^#[[:space:]]*scan:[[:space:]]*all[[:space:]]*$' -- "$patterns_file"; then
  scan_all=true
fi

# --- what to scan ------------------------------------------------------------
files=()
if [ -n "$tree" ]; then
  [ -d "$tree" ] || { echo "hygiene: $tree is not a directory" >&2; exit "$EXIT_BROKEN"; }
  while IFS= read -r -d '' path; do files+=("$path"); done \
    < <(find "$tree" ! -type d -not -path '*/.git/*' -print0)
else
  while IFS= read -r -d '' path; do files+=("$path"); done \
    < <(git ls-files -z --cached --others --exclude-standard)
fi

# A pattern table is the one place forbidden shapes are meant to be written
# down, so pattern tables are excluded from a scan. "Pattern table" means a
# file named *-patterns.tsv sitting DIRECTLY in scripts/ -- not any path
# anywhere in the tree that happens to end that way, which would let anyone
# hide a credential by choosing a filename.
scanned=()
for path in ${files+"${files[@]}"}; do
  case "$path" in
    scripts/*-patterns.tsv)
      if [ "${path#scripts/}" = "$(basename -- "$path")" ]; then continue; fi
      ;;
  esac
  scanned+=("$path")
done

if [ "${#scanned[@]}" -eq 0 ]; then
  echo "hygiene: nothing to scan; a scan of no files is not a pass" >&2
  exit "$EXIT_BROKEN"
fi

# --- the decoded view ---------------------------------------------------------
# Written beside the tree, never instead of it: the bytes on disk are still
# scanned, and this is a second view of the same files. A file carrying no
# encoded strings has no view and no mirror file, so the mirror is small.
mirror="$(mktemp -d)" || { echo "hygiene: mktemp -d failed" >&2; exit "$EXIT_BROKEN"; }

decoded_count=0
if ! decoded_count="$(printf '%s\0' ${scanned+"${scanned[@]}"} \
      | python3 "${here}/hygiene-decode.py" --into "$mirror")"; then
  echo "hygiene: the decoded view could not be built; a scan that skips it is" \
       "a scan of the escaping, not of the content" >&2
  exit "$EXIT_BROKEN"
fi

decoded_files=()
while IFS= read -r -d '' path; do decoded_files+=("$path"); done \
  < <(find "$mirror" ! -type d -print0)

# Check readability once, up front. Otherwise the first pattern's grep fails,
# its stderr is discarded, and the scan dies with a status and no filename.
for path in ${scanned+"${scanned[@]}"}; do
  [ -r "$path" ] || {
    echo "hygiene: cannot read ${path}; a file the scan cannot open is not clean" >&2
    exit "$EXIT_BROKEN"
  }
done

# Split by whether grep would call the file binary. Every pattern runs over the
# text files; only patterns flagged `b` run over the binary ones. Scanning a
# binary with a loose heuristic produces noise, but never scanning it at all
# would hide a committed credential, so precise patterns still go there.
# A file of nothing but blank lines classifies as binary and is therefore only
# credential-scanned, which is all it could ever carry.
text_files=()
binary_files=()
for path in ${decoded_files+"${decoded_files[@]}"}; do
  text_files+=("$path")
done
for path in ${scanned+"${scanned[@]}"}; do
  if grep -Iq . -- "$path" 2>/dev/null || [ ! -s "$path" ]; then
    text_files+=("$path")
  else
    binary_files+=("$path")
  fi
done

# Under `scan: all` a file that is not scannable text is a finding in itself.
# Reporting it as clean would be a lie, and scanning it byte-wise would find
# nothing in a UTF-16 document however hostile its contents.
if [ "$scan_all" = true ] && [ "${#binary_files[@]}" -gt 0 ]; then
  for path in ${binary_files+"${binary_files[@]}"}; do
    echo "hygiene: unscannable-encoding: ${path}: not scannable text;" \
         "this surface must be UTF-8" >&2
  done
  echo "hygiene: ${#binary_files[@]} unscannable file(s) across ${#scanned[@]} file(s)" >&2
  dirty
fi

# --- embedded images ---------------------------------------------------------
# BINARY BYTES IN TEXT CLOTHING (#278). An image embedded in a text file as a
# base64 data URI -- an SVG's `<feImage>` PNG -- is bytes, and #233 ruled a
# shape inside bytes names nothing: the loose patterns find `internal-ticket-id`
# in base64 at the rate they find it in random bytes. So the loose patterns
# read each text file's PROSE: `hygiene-datauri.py` writes a view with every
# payload that IS an image -- by its decoded bytes, not its label -- blanked,
# line and column numbers unchanged, and names the original where nothing was
# blanked. The `b` (credential) patterns still read every original, whole, as
# #240 left them (#279's review: a credential cut at a view's edge escaped).
# `check-history.py` scans its patch files through this script, so the history
# reads the same. Under `scan: all` every pattern reads every byte.
prose_files=(${text_files+"${text_files[@]}"})
origins=()
proses=()
if [ "$scan_all" != true ] && [ "${#text_files[@]}" -gt 0 ]; then
  datauri="$(mktemp -d)" || { echo "hygiene: mktemp -d failed" >&2; exit "$EXIT_BROKEN"; }
  if ! printf '%s\0' ${text_files+"${text_files[@]}"} \
       | python3 "${here}/hygiene-datauri.py" --into "$datauri" > "${datauri}/scan"; then
    echo "hygiene: the prose views could not be built; a scan that reads an" \
         "image as prose, or skips the file, is not this scan" >&2
    exit "$EXIT_BROKEN"
  fi
  prose_files=()
  i=0
  while IFS= read -r -d '' path; do
    prose_files+=("$path")
    if [ "$path" != "${text_files[i]}" ]; then
      origins+=("${text_files[i]}"); proses+=("$path")
    fi
    i=$((i + 1))
  done < "${datauri}/scan"
  if [ "$i" -ne "${#text_files[@]}" ]; then
    echo "hygiene: the prose views name ${i} file(s) for ${#text_files[@]}; a scan" \
         "that lost a file is not this scan" >&2
    exit "$EXIT_BROKEN"
  fi
fi

# A hit in a prose view is a hit in the file it came from.
from_view() {
  local line="$1" i=0
  while [ "$i" -lt "${#origins[@]}" ]; do
    case "$line" in
      "${proses[i]}:"*) printf '%s' "${origins[i]}${line#"${proses[i]}"}"; return ;;
    esac
    i=$((i + 1))
  done
  printf '%s' "$line"
}

# --- scan --------------------------------------------------------------------
# grep's output goes to a file rather than a command substitution: a match
# inside a binary carries NUL bytes, which `$(...)` discards with a warning on
# stderr. A file keeps grep's exit status ours to read and keeps the noise out.
matchfile="$(mktemp)" || { echo "hygiene: mktemp failed" >&2; exit "$EXIT_BROKEN"; }

patterns=0
hits=0

# `-a` rather than `-I`: a file grep would classify as binary must still be
# searched. A credential inside one is exactly as committed as a credential in
# a text file, and skipping it while counting the file as clean is a hole.
# `-H` because with a single file grep would otherwise name no file at all.
#
# The trailing `|| [ -n "$label" ]` reads a final line with no newline, which
# would otherwise drop the last pattern in the table silently.
while IFS=$'\t' read -r label flags regex || [ -n "${label:-}" ]; do
  case "$label" in ''|\#*) continue ;; esac
  [ -n "${regex:-}" ] || continue
  patterns=$((patterns + 1))

  opts=(-n -a -H -E)
  case "${flags:-}" in *i*) opts+=(-i) ;; esac

  # Read once per PATTERN, not once per hit. A declared exception does not
  # touch $regex itself -- it is a subtraction applied to a matched LINE,
  # below, so the pattern keeps the exact shape it was written with.
  exception="$(exception_for "$label")"
  sed_flags="g"
  case "${flags:-}" in *i*) sed_flags="gI" ;; esac

  case "${flags:-}" in
    *b*) targets=(${text_files+"${text_files[@]}"} ${binary_files+"${binary_files[@]}"}) ;;
    *) targets=(${prose_files+"${prose_files[@]}"}) ;;
  esac
  [ "${#targets[@]}" -gt 0 ] || continue

  start=0
  while [ "$start" -lt "${#targets[@]}" ]; do
    part=("${targets[@]:start:CHUNK}")
    rc=0
    grep ${opts+"${opts[@]}"} -e "$regex" -- ${part+"${part[@]}"} > "$matchfile" 2>/dev/null || rc=$?

    case "$rc" in
      0)
        while IFS= read -r line; do
          [ -n "$line" ] || continue
          if [ -n "$exception" ]; then
            # Remove every occurrence of the declared-safe form from the
            # line, then ask the UNCHANGED pattern whether anything is left.
            # If nothing is, every hit on this line was a forge's own remote
            # form (or whatever else was declared) and the line is clean; a
            # line carrying a private form beside a public one still has
            # something left over and still fires below.
            #
            # THE EXIT STATUS IS CHECKED, not just the output. An exception
            # regex containing an unescaped `/` breaks `sed -E "s/${exception}
            # //${sed_flags}"`'s own delimiter -- a fresh-instance review of
            # #83 reproduced it -- and unchecked, that failure did two wrong
            # things at once under `set -e`: it killed the whole scan with
            # EXIT_DIRTY (1, "found something") rather than EXIT_BROKEN (2,
            # "could not run"), and it did so before the line that tripped it
            # was ever reported, so the exit code that told an operator to go
            # rewrite commits was raised by a malformed exception table, not
            # by anything committed. Refused here, by name, instead.
            if ! stripped="$(printf '%s' "$line" | sed -E "s/${exception}//${sed_flags}")"; then
              echo "hygiene: the exception for '${label}' could not be applied" \
                "to a matched line -- check it is a valid, slash-free POSIX ERE" >&2
              exit "$EXIT_BROKEN"
            fi
            printf '%s' "$stripped" | grep -qE "$regex" || continue
          fi
          # A hit in the mirror is a hit in the file it was decoded from, and
          # says so. Reporting the temporary path would name a file that is
          # gone by the time anyone reads the message.
          [ "${#origins[@]}" -eq 0 ] || line="$(from_view "$line")"
          case "$line" in
            "$mirror"/*) line="(decoded) ${line#"$mirror"/}" ;;
          esac
          echo "hygiene: ${label}: ${line:0:MAX_REPORT}" >&2
          hits=$((hits + 1))
        # In the C locale, so that tr reads bytes. Under a UTF-8 locale a BSD tr
        # stops at a binary file's first invalid byte and no line is read.
        done < <(LC_ALL=C tr -d '\0' < "$matchfile")
        ;;
      1) : ;;  # no match, which is the point
      *)
        echo "hygiene: grep failed with status ${rc} on pattern '${label}'" >&2
        exit "$EXIT_BROKEN"
        ;;
    esac
    start=$((start + CHUNK))
  done
done < "$patterns_file"

if [ "$patterns" -eq 0 ]; then
  echo "hygiene: pattern file defines no patterns; that is not a pass" >&2
  exit "$EXIT_BROKEN"
fi

if [ "$hits" -gt 0 ]; then
  echo "hygiene: ${hits} forbidden match(es) across ${#scanned[@]} file(s)" >&2
  dirty
fi

# --- the literals that have no shape ------------------------------------------
# Run over the same list, and over each file's decoded view, which the scanner
# derives itself. A pattern can be given a looser boundary to reach through an
# escape; a digest cannot, so this half needs the decoding more than the other.
digests=0
printf '%s\0' ${scanned+"${scanned[@]}"} \
  | python3 "${here}/check-hashes.py" --table "$hashes_file" || digests=$?
case "$digests" in
  0) : ;;
  1) dirty ;;
  *)
    echo "hygiene: check-hashes.py exited ${digests}; a literal scan that did" \
         "not run is not a literal scan that passed" >&2
    exit "$EXIT_BROKEN"
    ;;
esac

if [ "$scan_all" = true ]; then
  echo "hygiene: ${#scanned[@]} file(s) clean against ${patterns} pattern(s)" \
       "(every pattern over every file; this table sets 'scan: all')"
else
  echo "hygiene: ${#scanned[@]} file(s) clean against ${patterns} pattern(s)" \
       "($((${#text_files[@]} - decoded_count)) text, ${#binary_files[@]} binary," \
       "the latter searched only for credential shapes;" \
       "${#proses[@]} read as prose with their embedded images blanked;" \
       "${decoded_count} decoded view(s) scanned beside them)"
fi
verdict=0
