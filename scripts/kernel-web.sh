#!/usr/bin/env bash
# Gathers the kernel's files a browser needs, and no others, into
# unkernel-web/ (not in git). Trunk runs this before each build (Trunk.toml)
# and then copies that folder beside the app as dist/unkernel/
# (crates/app/index.html). Nothing in unkernel/ is changed.
#
#   unkernel/                                   unkernel-web/
#     tools.js                             ──►    the same paths, so
#     vendor/alpine.erofs                  ──►    tools.js finds each file
#     vendor/instance-tools.erofs, …-bun   ──►    where it always did
#     vendor/unkernel/LICENSE, …           ──►
#     vendor/unkernel/dist/web.mjs         ──►
#       and every .mjs it imports          ──►
#     vendor/unkernel/dist/unkernel.wasm   ──►
#
# Left out, about 4 MB: Node's entry and the command line (node.mjs,
# cli.mjs, their chunks), the TypeScript types (*.d.mts), README.md and
# package.json, which no browser asks for; and the GPU renderers (virgl.mjs,
# virgl.wasm, kwvk-naga.wasm). web.mjs only holds the renderers' addresses:
# it fetches them when a kernel is made with `gl`, `vk` or `gpu`, at the
# guest's first use, and tools.js asks for none of those.
#
# The licences stay: the kernel is GPL-2.0, so they go wherever it goes, and
# so do those of the build tools (Python, Bun) with their images.
#
# By hand: scripts/kernel-web.sh (it takes nothing, and says nothing when
# all went well).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
from="$root/unkernel"
# Always this folder, never one given by hand: what is in it and not wanted
# is removed at the end.
into="$root/unkernel-web"

# What is copied, each by its path under unkernel/. The first lines are
# named by hand: nothing imports them, they are fetched by address.
wanted=(
  tools.js
  vendor/alpine.erofs
  vendor/instance-tools.erofs
  vendor/instance-tools.LICENSES.txt
  vendor/instance-bun.erofs
  vendor/instance-bun.LICENSES.txt
  vendor/unkernel/LICENSE
  vendor/unkernel/LICENSE-MIT
  vendor/unkernel/THIRD-PARTY.md
  vendor/unkernel/dist/unkernel.wasm
)

# Every .mjs file `$1` imports, as paths under unkernel/, one a line: both
# `from "./x.mjs"` (loaded with it) and `import("./x.mjs")` (loaded later).
# An import whose address is worked out while running is not seen: those
# are the renderers above.
imports_of() {
  local folder
  folder="$(dirname "$1")"
  { grep -oE '(from|import)[[:space:]]*\(?[[:space:]]*"\.\.?/[^"]+\.mjs"' "$from/$1" || true; } \
    | sed -E 's/^[^"]*"//; s/"$//' \
    | while read -r named; do
        # "vendor/x/dist" + "./_chunks/core.mjs" → "vendor/x/dist/_chunks/core.mjs"; "." + "./bun.mjs" → "bun.mjs"
        (cd "$from/$folder" && cd "$(dirname "$named")" && inside="${PWD#"$from"}/$(basename "$named")" && printf '%s\n' "${inside#/}")
      done
}

# From tools.js, follow the imports until no new file turns up, so a new
# version of the kernel brings its new files without this list being edited.
seen=" "
queue=(tools.js)
while [ "${#queue[@]}" -gt 0 ]; do
  file="${queue[0]}"
  queue=("${queue[@]:1}")
  case "$seen" in *" $file "*) continue ;; esac
  seen="$seen$file "
  if [ ! -f "$from/$file" ]; then
    echo "kernel-web: unkernel/$file is imported but is not there" >&2
    exit 1
  fi
  [ "$file" = tools.js ] || wanted+=("$file")
  while read -r found; do
    [ -n "$found" ] && queue+=("$found")
  done < <(imports_of "$file")
done

# Copy what differs (the kernel is 12 MB, the build tools 9 and 50: most builds copy nothing).
for file in "${wanted[@]}"; do
  if [ ! -f "$from/$file" ]; then
    echo "kernel-web: unkernel/$file is not there" >&2
    exit 1
  fi
  mkdir -p "$into/$(dirname "$file")"
  cmp -s "$from/$file" "$into/$file" || cp "$from/$file" "$into/$file"
done

# Remove what an earlier run left that is no longer wanted, and the folders
# that leaves empty.
list=" ${wanted[*]} "
(cd "$into" && find . -type f) | sed 's|^\./||' | while read -r there; do
  case "$list" in *" $there "*) ;; *) rm -f "$into/$there" ;; esac
done
find "$into" -type d -empty -delete
