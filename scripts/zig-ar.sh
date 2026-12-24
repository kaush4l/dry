#!/usr/bin/env bash
# The archiver that goes with scripts/zig-cc.sh: a Mac's own writes archives
# that only a Mac's linker reads.
exec zig ar "$@"
