#!/usr/bin/env bash
# A C compiler for another machine, for cargo: zig, which carries the C
# library's headers of every system it builds for, so a Mac can check the
# Linux and Windows builds with nothing else installed.
#
#   ZIG_TARGET=x86_64-linux-gnu CC_x86_64_unknown_linux_gnu=scripts/zig-cc.sh cargo check …
#
# Cargo's build scripts also say the target, in Rust's spelling, which zig
# does not read: that word is left out and ZIG_TARGET is said instead.
set -euo pipefail

: "${ZIG_TARGET:?say which machine to compile for, such as ZIG_TARGET=x86_64-linux-gnu}"
said=()
for word in "$@"; do
  case "$word" in
    --target=*) ;;
    *) said+=("$word") ;;
  esac
done
exec zig cc -target "$ZIG_TARGET" ${said[@]+"${said[@]}"}
