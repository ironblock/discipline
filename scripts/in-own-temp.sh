#!/usr/bin/env bash
# Run a program with a temporary folder of its own, and remove that folder once
# the program has ended: in-own-temp.sh PROGRAM [ARG ...]
#
# Cargo runs each test program through this (.cargo/config.toml), and verify.sh
# each scenario. So what a test makes in the temporary folder, and what the
# programs that it starts leave there, goes with it, also where the test failed
# or its program was killed. Where this script was killed as well, the next one
# removes what is left.
set -u
near="${TMPDIR:-/tmp}"
near="${near%/}"
for left in "$near"/diet-run-*; do
  of="${left##*/diet-run-}"
  of="${of%%-*}"
  case "$of" in "" | *[!0-9]*) continue ;; esac
  kill -0 "$of" 2>/dev/null || rm -rf -- "$left"
done
own="$(mktemp -d "$near/diet-run-$$-XXXXXX")" || exit 1
trap 'rm -rf -- "$own"' EXIT
TMPDIR="$own" "$@"
