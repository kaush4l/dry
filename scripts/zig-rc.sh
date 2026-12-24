#!/usr/bin/env bash
# The Windows resource compiler (it puts the app's manifest into its .exe),
# for checking the Windows build on a Mac: zig's, spoken to as GNU's
# `windres`, the only one the build script asks for a GNU target.
#
#   RC_x86_64_pc_windows_gnu=scripts/zig-rc.sh cargo check --target x86_64-pc-windows-gnu …
set -euo pipefail

# The build script asks who this is before it uses it.
if [ "${1:-}" = "-V" ]; then
  echo "GNU windres, answered by zig rc"
  exit 0
fi

options=(/:output-format coff)
input=""
output=""
while [ $# -gt 0 ]; do
  case "$1" in
    --input) input="$2"; shift ;;
    --output) output="$2"; shift ;;
    --include-dir|-I) options+=(/i "$2"); shift ;;
    -D) options+=(/d "$2"); shift ;;
    --output-format=coff) ;;           # said above
    *) echo "zig-rc: $1 is not an option this script knows." >&2; exit 1 ;;
  esac
  shift
done
exec zig rc "${options[@]}" -- "$input" "$output"
