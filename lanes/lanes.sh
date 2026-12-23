#!/bin/sh
# Runs the lanes. Each lane is started, checked and stopped the same way.
#
#   ./lanes.sh up [lane ...]      start lanes with the real model (shared/models/local.md)
#   ./lanes.sh down [lane ...]    stop what this script started
#   ./lanes.sh status             what runs
#   ./lanes.sh logs <lane>        follow a lane's output
#   ./lanes.sh check [lane ...]   the loop: start with the scripted model, check, kill, start again, check;
#                                 then each backend again with each other model API (messages, responses,
#                                 command) and its own checks, and the model files a lane must refuse
#   ./lanes.sh bench [lane ...]   the same work in each backend, timed
#   ./lanes.sh lines              code lines of each backend, as CONTRACT.md counts them
#
# Lanes: java (8081), python (8082), bun (8083), web (3000). Left out: all.
set -u
cd "$(dirname "$0")" || exit 1
ROOT=$(pwd)
RUN="$ROOT/.lanes"
ALL="java python bun web"
mkdir -p "$RUN"

port_of() { case $1 in java) echo 8081 ;; python) echo 8082 ;; bun) echo 8083 ;; web) echo 3000 ;; mock) echo 8090 ;; *) echo "There is no lane named $1. The lanes are: $ALL." >&2; exit 2 ;; esac; }
answers() { curl -s -o /dev/null -m 2 "http://127.0.0.1:$(port_of "$1")/$([ "$1" = mock ] && echo otlp || echo healthz)"; }

# The command that runs a lane, built: what is timed is what would be shipped.
command_of() {
  case $1 in
    java) echo "cd java && exec java -jar target/dry-lane.jar" ;;
    python) echo "cd python && exec uv run --no-dev python -m dry_lane" ;;
    bun) echo "cd bun && exec bun run src/main.ts" ;;
    web) echo "cd web && exec bun run start" ;;
    mock) echo "exec bun conformance/mock-model.ts" ;;
  esac
}

build() {
  case $1 in
    java) (cd java && ./mvnw -q -DskipTests package) ;;
    python) (cd python && uv sync -q) ;;
    web) (cd web && bun run build) ;;
  esac >"$RUN/$1.build.log" 2>&1 || { echo "$1 does not build: see $RUN/$1.build.log"; tail -20 "$RUN/$1.build.log"; exit 1; }
}

# Before anything is built: a build would replace the files a running lane still reads.
must_be_free() {
  for lane in "$@"; do
    answers "$lane" || continue
    echo "Something already answers on port $(port_of "$lane"): stop it first (./lanes.sh down $lane)." >&2
    exit 1
  done
}

# When a process began. Kept beside its number, because a number is used again after a while.
began() { ps -o lstart= -p "$1" 2>/dev/null; }

# start <lane> <state folder>: in a process group of its own, so stopping it stops all of it.
start() {
  LANE_STATE="$2" PORT=$(port_of "$1") perl -e 'setpgrp(0,0); exec @ARGV' sh -c "$(command_of "$1")" >>"$RUN/$1.log" 2>&1 &
  pid=$!
  { echo $pid; began $pid; } >"$RUN/$1.pid"
  started="${started:-} $1"
  tries=0
  until answers "$1"; do
    tries=$((tries + 1))
    if [ $tries -gt 300 ] || ! kill -0 $pid 2>/dev/null; then
      echo "$1 did not start: the end of $RUN/$1.log:"; tail -20 "$RUN/$1.log"
      [ -n "${soft:-}" ] && return 1 # a pass of the loop that goes on with the next lane
      exit 1
    fi
    sleep 0.2
  done
}

# stop <lane> [signal]: only what start made. Fails when it had to be killed after 5 s.
stop() {
  [ -f "$RUN/$1.pid" ] || return 0
  pid=$(sed -n 1p "$RUN/$1.pid")
  if [ "$(sed -n 2p "$RUN/$1.pid")" != "$(began "$pid")" ]; then rm -f "$RUN/$1.pid"; return 0; fi # it ended by itself
  kill "-${2:-TERM}" -- "-$pid" 2>/dev/null
  tries=0
  while kill -0 -- "-$pid" 2>/dev/null && [ $tries -lt 50 ]; do tries=$((tries + 1)); sleep 0.1; done
  late=0
  [ "${2:-TERM}" != KILL ] && kill -0 -- "-$pid" 2>/dev/null && late=1
  kill -KILL -- "-$pid" 2>/dev/null
  wait "$pid" 2>/dev/null # else the shell writes "Killed" among the results
  rm -f "$RUN/$1.pid"
  [ $late = 0 ] || { echo "$1 did not stop within 5 s of being told to, so it was killed." >&2; return 1; }
}

up() {
  must_be_free "$@"
  for lane in "$@"; do build "$lane"; done
  for lane in "$@"; do
    start "$lane" "$ROOT/$lane/state"
    echo "$lane runs on http://localhost:$(port_of "$lane")"
  done
}

# The model files that must stop a lane at its start, and the one that must not: conformance/refusals.ts.
refusals() {
  for lane in "$@"; do
    [ "$lane" = web ] && continue
    bun conformance/refusals.ts "$lane" "$(command_of "$lane")" || result=1
  done
}

# Every backend again, started with the scripted model spoken to in another API: the conversation checks
# that do not depend on the API, and that API's own (conformance/check.ts --api). One pass for each API.
api_passes() {
  backends=""
  for lane in "$@"; do [ "$lane" = web ] || backends="$backends $lane"; done
  [ -n "$backends" ] || return 0
  for api in messages responses command; do
    for lane in $backends; do stop "$lane" KILL; done
    DRY_MODEL_FILE="$ROOT/shared/models/mock-$api.md"
    export DRY_MODEL_FILE
    # A lane that cannot start with this model file fails this pass; the others are checked.
    running=""
    soft=1
    for lane in $backends; do start "$lane" "$state/$lane-$api" && running="$running $lane" || result=1; done
    soft=""
    # shellcheck disable=SC2086
    [ -n "$running" ] && { bun conformance/check.ts $running --api "$api" || result=1; }
  done
  # The next step (and the lanes' end) wants them as the first pass had them.
  for lane in $backends; do stop "$lane" KILL; done
  DRY_MODEL_FILE="$ROOT/shared/models/mock.md"
  export DRY_MODEL_FILE
  for lane in $backends; do start "$lane" "$state/$lane"; done
}

# MCP servers (CONTRACT.md section 17): their own engines, model and fake server, then a restart, then the files that must stop a start.
mcp_pass() {
  backends=""
  for lane in "$@"; do [ "$lane" = web ] || backends="$backends $lane"; done
  [ -n "$backends" ] || return 0
  for lane in $backends; do stop "$lane" KILL; done
  FAKE_MCP="$ROOT/conformance/fake-mcp.ts" FAKE_SECRET=test-secret-word FAKE_OTHER=another-test-word
  LANE_SHARED="$ROOT/shared/mcp" DRY_MODEL_FILE="$ROOT/shared/mcp/models/mcp.md"
  export FAKE_MCP FAKE_SECRET FAKE_OTHER LANE_SHARED DRY_MODEL_FILE
  running=""
  soft=1
  for lane in $backends; do start "$lane" "$state/$lane-mcp" && running="$running $lane" || result=1; done
  soft=""
  # shellcheck disable=SC2086
  [ -n "$running" ] && { bun conformance/mcp-check.ts $running || result=1; }
  for lane in $running; do
    stop "$lane" KILL
    # The check (and its scripted model) first, so the restored instances find the model listening.
    bun conformance/mcp-check.ts "$lane" --restarted &
    checking=$!
    start "$lane" "$state/$lane-mcp"
    wait "$checking" || result=1
  done
  for lane in $backends; do stop "$lane" KILL; done
  for lane in $backends; do bun conformance/mcp-check.ts "$lane" --refusals "$(command_of "$lane")" || result=1; done
  unset LANE_SHARED FAKE_MCP FAKE_SECRET FAKE_OTHER
  DRY_MODEL_FILE="$ROOT/shared/models/mock.md"
  export DRY_MODEL_FILE
  for lane in $backends; do start "$lane" "$state/$lane"; done
}

check() {
  DRY_MODEL_FILE="$ROOT/shared/models/mock.md"
  OTEL_EXPORTER_OTLP_ENDPOINT="http://127.0.0.1:8090"
  # The key of the model files that name one (mock-messages.md, mock-responses.md): read when a request is sent.
  DRY_MOCK_KEY="mock-key-for-the-check"
  export DRY_MODEL_FILE OTEL_EXPORTER_OTLP_ENDPOINT DRY_MOCK_KEY
  must_be_free mock "$@"
  state=$(mktemp -d "${TMPDIR:-/tmp}/dry-lanes.XXXXXX")
  trap 'for lane in ${started:-}; do stop $lane; done; rm -rf "$state"' EXIT
  trap 'exit 130' INT TERM
  for lane in "$@"; do build "$lane"; done
  start mock "$state"
  for lane in "$@"; do start "$lane" "$state/$lane"; done
  bun conformance/check.ts "$@" || result=1
  for lane in "$@"; do
    [ "$lane" = web ] && continue
    stop "$lane" KILL
    start "$lane" "$state/$lane"
    bun conformance/check.ts "$lane" --restarted || result=1
  done
  refusals "$@"
  api_passes "$@"
  mcp_pass "$@"
  # Told to stop while someone watches its events, as the page always does.
  for lane in "$@"; do
    curl -s -N -m 30 "http://127.0.0.1:$(port_of "$lane")/v1/events" >/dev/null &
    sleep 0.3
    stop "$lane" && echo "$lane stopped when told to, with an events stream open." || result=1
  done
  [ "${result:-0}" = 0 ] && echo "All of it passed: $*" || echo "Not all of it passed."
  exit "${result:-0}"
}

# Lines that are not blank, not a comment and not an import: what a reader has to read.
lines() {
  for lane in java python bun; do
    case $lane in java) files=$(find java/src/main -name '*.java') ;; python) files=$(find python/dry_lane -name '*.py') ;; bun) files=$(find bun/src -name '*.ts') ;; esac
    # shellcheck disable=SC2086
    count=$(cat $files | grep -vE '^[[:space:]]*$|^[[:space:]]*(//|#|\*|/\*|\*/|""")|^(import|from [a-z_.]+ import|package) ' | wc -l | tr -d ' ')
    echo "$lane  $count"
  done
}

bench() {
  must_be_free "$@"
  for lane in "$@"; do build "$lane"; done
  bun conformance/bench.ts "$@"
}

what=${1:-help}
[ $# -gt 0 ] && shift
[ $# -gt 0 ] && chosen="$*" || chosen=$ALL
for lane in $chosen; do port_of "$lane" >/dev/null || exit 2; done
case $what in
  up) up $chosen; echo "The chat page: http://localhost:3000 (Next.js) or http://localhost:8083 (Bun alone)" ;;
  down) for lane in $chosen mock; do stop "$lane"; done ;;
  status) for lane in $ALL mock; do answers "$lane" && echo "$lane  runs on $(port_of "$lane")" || echo "$lane  -"; done ;;
  logs) tail -f "$RUN/${chosen%% *}.log" ;;
  check) check $chosen ;;
  lines) lines ;;
  bench) [ "$chosen" = "$ALL" ] && chosen="java python bun"; bench $chosen ;;
  *) sed -n '2,12p' "$0" | cut -c3- ;;
esac
