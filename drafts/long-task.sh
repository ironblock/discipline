#!/bin/bash
# long-task.sh -- one run of the long task (drafts/long-task.regimen.toml) with nobody in the operator's seat.
#
#   long-task.sh HOME_DIR HIDDEN_DIR ENDPOINT ASKS [--regimen FILE] [--window TOKENS] [--stop-after CALLS]
#
# HOME_DIR      the model's home folder: it holds the reference checkout the asks name (git/reference/Babylon), and
#               `work`, the worktree, where the model's commands run and write.
# HIDDEN_DIR    what the model's commands may not read: `log`, with the session's log, its record and the regimen it
#               ran under, and `browser`, the browser's state. They may read `log/files` and `log/background`, where
#               `serve` keeps a capped tool output whole and a background command's output, and tells the model so.
# ENDPOINT      the name of an [endpoints] table in the per-user config (diet/drive/BEGIN.md, "A profile"): its `url`,
#               and its `key_file` when it has one.
# ASKS          a JSON list of strings. Each is sent as an ask once the turn before it has settled.
# --regimen     the regimen the run starts under, in place of drafts/long-task.regimen.toml. Under
#               drafts/long-task-interview.regimen.toml the harness rebuilds the context before the window fills, and
#               asks the model first.
# --window      the declared context window, in tokens, written over the regimen's `context_window` line.
# --stop-after  `serve`'s own stop: after that many trunk calls, or at its next refill, the session ends.
#
# It starts the run's browser (t1-browser.sh) and `serve`, both with HOME_DIR as their home, so the `~` of an ask is
# the model's home. It sends the asks, ends the session, which writes the record, and stops the browser.
# The model's PATH is this script's own, the browser's `chrome-devtools` first, less any entry under the caller's home.
# DIET_SANDBOX_SECRETS, when set, is the operator's deny list (BEGIN.md); the caller's home and this run's own files
# in HIDDEN_DIR are added to it, so neither folder may lie under the caller's home.
# The head is T1's (diet/drive/heads/t1.md), and the model's name the substrate's `served_model` in the registry.
set -euo pipefail
die() { echo "long-task: $*" >&2; exit 1; }
usage() { sed -n '2,/^$/s/^# \{0,1\}//p' "$0" >&2; exit 2; }

[ $# -ge 4 ] || usage
home=$(cd "$1" && pwd -P) || die "no home at $1"
hidden=$(cd "$2" && pwd -P) || die "no hidden folder at $2"
endpoint=$3 asks=$4 regimen= window= stop=
shift 4
while [ $# -gt 0 ]; do
  [ $# -ge 2 ] || usage
  case $1 in
    --regimen) regimen=$2 ;;
    --window) window=$2 ;;
    --stop-after) stop=$2 ;;
    *) usage ;;
  esac
  shift 2
done
here=$(cd "$(dirname "$0")" && pwd)
repo=$(dirname "$here")
drive=$repo/target/debug/diet-drive
[ -x "$drive" ] || die "no $drive: cargo build -p discipline-diet --bin diet-drive"
regimen=${regimen:-$here/long-task.regimen.toml}
[ -f "$regimen" ] || die "no regimen at $regimen"
jq -e 'type == "array" and length > 0 and all(type == "string")' "$asks" > /dev/null || die "$asks is not a JSON list of strings"

# The endpoint's table in the per-user config: its url, and its key file.
config=${XDG_CONFIG_HOME:-$HOME/.config}/discipline/drive.toml
table=$(awk -v t="[endpoints.$endpoint]" '$0 == t { on = 1; next } /^\[/ { on = 0 } on' "$config")
url=$(sed -n 's/^url *= *"\(.*\)"$/\1/p' <<< "$table")
key=$(sed -n 's/^key_file *= *"\(.*\)"$/\1/p' <<< "$table")
[ -n "$url" ] || die "$config names no endpoint $endpoint with a url"
key=${key/#\~/$HOME}

log=$hidden/log
mkdir -p "$log" "$home/work"
if [ -n "$window" ]; then
  sed "s/^context_window = .*/context_window = $window/" "$regimen" > "$log/regimen.toml"
else
  cp "$regimen" "$log/regimen.toml"
fi

# What the session's commands are denied, beside the regimen's own secrets: the operator's list, the caller's home,
# and this run's own files.
deny=${DIET_SANDBOX_SECRETS:-}
[ "$deny" != none ] || deny=
for private in "$HOME" "$log"/{regimen.toml,session.log,serve.out,serve.err,browser.out,curl.cfg} \
  "$hidden"/browser/{chrome-profile,daemon.log,browser.state,browser.env,caffeinate.pid,shots}; do
  deny=${deny:+$deny:}$private
done

serve= addr=
call() { curl -sS -K "$log/curl.cfg" "$@"; }
post() { call --fail -H 'Content-Type: application/json' -d @- "http://$addr/commands" > /dev/null; }
# Wait until the session is idle. 1 once it has ended: its stop, or `serve` gone.
settled() {
  local state
  while kill -0 "$serve" 2> /dev/null; do
    state=$(call "http://$addr/wait?until=idle&timeout=30" 2> /dev/null) || return 1
    case $(jq -r 'if .session == "ended" then "ended" elif .idle then "idle" else "busy" end' <<< "$state" 2> /dev/null) in
      idle) return 0 ;;
      busy) ;;
      *) return 1 ;;
    esac
  done
  return 1
}
# End the session, a running turn cancelled first, and wait for `serve` to write its record and exit; then the browser.
finish() {
  local code=$? turn
  trap - EXIT
  if [ -n "$addr" ] && kill -0 "$serve" 2> /dev/null; then
    turn=$(call "http://$addr/state" 2> /dev/null | jq -r '.turn | select(.state == "running" or .state == "awaiting-approval") | .number' 2> /dev/null) || turn=
    [ -z "$turn" ] || jq -cn --argjson turn "$turn" '{kind: "cancel", turn: $turn}' | post 2> /dev/null || true
    settled || true
    echo '{"kind":"end"}' | post 2> /dev/null || true
  elif [ -n "$serve" ]; then
    kill "$serve" 2> /dev/null || true
  fi
  [ -z "$serve" ] || wait "$serve" || code=$?
  if [ -f "$hidden/browser/browser.state" ]; then
    HOME=$home bash "$here/t1-browser.sh" stop "$hidden/browser" >> "$log/browser.out" 2>&1 || true
  fi
  rm -f "$log/drive.auth" "$log/curl.cfg"
  exit "$code"
}
trap finish EXIT
trap 'exit 143' INT TERM

# The browser, outside the sandbox: its socket and session id are the run's own.
HOME=$home bash "$here/t1-browser.sh" start "$hidden/browser" "$home/work" > "$log/browser.out" 2>&1 \
  || die "the browser did not start: $(tail -n 1 "$log/browser.out")"
# shellcheck disable=SC1091
. "$hidden/browser/browser.state"

# The credential every route of `serve` asks for: made here, kept off every command line, gone when the run ends.
(umask 077
  printf 'operator:%s\n' "$(openssl rand -hex 16)" > "$log/drive.auth"
  printf 'user = "%s"\n' "$(cat "$log/drive.auth")" > "$log/curl.cfg")

path=$hidden/browser/bin:$(tr ':' '\n' <<< "$PATH" | { grep -v -e "^$HOME/" -e "^$HOME\$" || true; } | paste -sd: -)
env HOME="$home" PATH="$path" DIET_SANDBOX_SECRETS="$deny" \
  CD4A_INTERNAL_DAEMON_SESSION_ID="$SID" CHROME_DEVTOOLS_MCP_NO_UPDATE_CHECKS=1 CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS=1 \
  npm_config_cache="$home/work/.npm-cache" pnpm_config_store_dir="$home/work/.pnpm-store" \
  "$drive" serve --endpoint "$url" ${key:+--key-file "$key"} --model Inkling-2-Mini \
  --head "$repo/diet/drive/heads/t1.md" --regimen "$log/regimen.toml" \
  --worktree "$home/work" --sandbox-unix-socket "$SOCKET" --auth-file "$log/drive.auth" --port 0 \
  --log "$log/session.log" --record "$log/session.record.jsonl" ${stop:+--stop-after "$stop"} \
  > "$log/serve.out" 2> "$log/serve.err" &
serve=$!
# Its first line names where it listens. A refused start says why on the same line, and exits.
until addr=$(head -n 1 "$log/serve.out" | jq -er '.listening' 2> /dev/null); do
  kill -0 "$serve" 2> /dev/null || die "serve did not start: $(cat "$log/serve.out" "$log/serve.err")"
  sleep 1
done

count=$(jq 'length' "$asks")
for ((i = 0; i < count; i++)); do
  jq -c --argjson i "$i" '{kind: "ask", text: .[$i]}' "$asks" | post || break
  settled || break
done
