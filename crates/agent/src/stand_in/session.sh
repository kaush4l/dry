#!/bin/bash
# Stands in for a program that goes on in a session (wire/session.rs), for tests: it reads and writes the lines
# that claude 2.1.356 did on 2026-12-25, asks the real server for its tools, and does what the file `steps`
# beside it says, one step after the other. Started again, it goes on at the next step.
#
#   call files.write {"path":"a.txt"}    asks for a tool, and waits for what it gives
#   both one.look {} two.look {}         asks for two in one answer
#   words Done.                          says this; `end` after it ends the turn
#   sleep 5 | raw {…} | code 3 | die     waits; writes a line as it is; ends with a code; is killed
#
# What it is told and given stands in `heard`: each start with its arguments, each line, each result.
here=$(cd "$(dirname "$0")" && pwd)
[ "$1" = --version ] && { echo "9.9.9 (stand-in)"; exit; }
heard() { printf '%s\n' "$1" >> "$here/heard"; }
out() { printf '%s\n' "$1"; }
event() { out "{\"type\":\"stream_event\",\"session_id\":\"$session\",\"parent_tool_use_id\":null,\"event\":$1}"; }
field() { printf '%s' "$line" | sed "s/.*\"$1\":\"\([^\"]*\)\".*/\1/"; }
ask() { curl -sN -m 100 -H "Authorization: Bearer $DRY_TOOLS_KEY" -d "$1" "$address"; }

session=s-$$ address= resumed=
for given in "$@"; do
  case $given in
    --resume=*) session=${given#--resume=} resumed=yes ;;
    --address=*) address=${given#--address=} ;;
    --instructions=*) heard "instructions $(cat "${given#--instructions=}")" ;;
  esac
done
heard "start $* | ${STAND_IN_KEEPS-none} ${STAND_IN_TAKES-none} $(pwd -P)"
echo $$ > "$here/pid"
case $resumed$session in yesgone*) echo "No conversation found with session ID" >&2; exit 1 ;; esac

# Looks for a second whether something was said; an interrupt ends what it is at.
is_cut=
looks() {
  if read -r -t 1 line; then
    heard "line $line"
    case $line in
      *'"subtype":"interrupt"'*) out "{\"type\":\"control_response\",\"response\":{\"subtype\":\"success\",\"request_id\":\"$(field request_id)\"}}"; is_cut=yes ;;
      *'"type":"user"'*) id=$(field uuid); waiting="$waiting $id"; out "{\"type\":\"command_lifecycle\",\"command_uuid\":\"$id\",\"state\":\"queued\"}" ;;
    esac
  fi
}
starts_message() { event '{"type":"message_start","message":{"model":"stand-in-1","content":[],"usage":{"input_tokens":2,"cache_creation_input_tokens":100,"cache_read_input_tokens":2000,"output_tokens":1}}}'; }
ends_message() { event "{\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"$1\"},\"usage\":{\"output_tokens\":40}}"; event '{"type":"message_stop"}'; }
result() { out "{\"type\":\"result\",\"subtype\":\"$1\",\"session_id\":\"$session\",\"is_error\":$2,\"modelUsage\":{\"stand-in-1\":{\"contextWindow\":200000}}}"; }
# (What was said meanwhile is read with the next message.)
reads() { for id in $waiting; do out "{\"type\":\"command_lifecycle\",\"command_uuid\":\"$id\",\"state\":\"started\"}"; done; waiting=; }
wants() { # number name with
  at=$(($1 - 1))
  event "{\"type\":\"content_block_start\",\"index\":$at,\"content_block\":{\"type\":\"tool_use\",\"id\":\"$session-$step-$1\",\"name\":\"mcp__dry__${2//./__}\",\"input\":{}}}"
  event "{\"type\":\"content_block_delta\",\"index\":$at,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"$(printf '%s' "$3" | sed 's/\\/\\\\/g; s/"/\\"/g')\"}}"
}
calls() { ask "{\"jsonrpc\":\"2.0\",\"id\":$1,\"method\":\"tools/call\",\"params\":{\"name\":\"${2//./__}\",\"arguments\":$3,\"_meta\":{\"claudecode/toolUseId\":\"$session-$step-$1\"}}}" > "$here/came-$1"; }
waits() { while [ -z "$is_cut" ] && jobs -r | grep -q .; do looks; done; [ -n "$is_cut" ] && kill $(jobs -p) 2> /dev/null; wait; }

waiting=
turn() {
  out "{\"type\":\"command_lifecycle\",\"command_uuid\":\"$(field uuid)\",\"state\":\"started\"}"
  ask '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' > "$here/tools"
  tools=$(grep -o '"name":"[^"]*"' "$here/tools" | sed 's/"name":"/"mcp__dry__/' | paste -s -d , -)
  out "{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"$session\",\"tools\":[$tools],\"mcp_servers\":[{\"name\":\"dry\",\"status\":\"connected\"}],\"claude_code_version\":\"9.9.9\"}"
  out '{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1798632000,"rateLimitType":"seven_day","unifiedWindows":{"seven_day":{"utilization":0.27,"resetsAt":1798632000,"status":"allowed"}}}}'
  is_cut=
  while [ -z "$is_cut" ]; do
    step=$(($(cat "$here/at" 2> /dev/null || echo 0) + 1))
    echo $step > "$here/at"
    read -r what rest <<< "$(sed -n "${step}p" "$here/steps")"
    case $what in
      call) reads; starts_message; wants 1 "${rest%% *}" "${rest#* }"; ends_message tool_use
        calls 1 "${rest%% *}" "${rest#* }" & waits; heard "gave $(sed -n 's/^data: //p' "$here/came-1")" ;;
      both) reads; read -r one with two and <<< "$rest"; starts_message; wants 1 "$one" "$with"; wants 2 "$two" "$and"; ends_message tool_use
        calls 1 "$one" "$with" & calls 2 "$two" "$and" & waits
        for n in 1 2; do heard "gave $n $(sed -n 's/^data: //p' "$here/came-$n")"; done ;;
      words) reads; starts_message; event '{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}'
        event "{\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"$rest\"}}"; ends_message end_turn ;;
      sleep) for ((n = 0; n < rest; n++)); do [ -n "$is_cut" ] || looks; done ;;
      raw) out "$rest" ;;
      code) echo "ended by its steps" >&2; exit "$rest" ;;
      die) kill -9 $$ ;;
      *) result success false; return ;;
    esac
  done
  result error_during_execution true
}
while read -r line; do
  heard "line $line"
  case $line in *'"type":"user"'*) turn ;; esac
done
