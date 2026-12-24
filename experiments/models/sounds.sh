#!/bin/sh
# Makes the sound the tests listen to, with the Mac's own voices, into the folder named: 16,000 samples a second,
# straight into files. It needs no permission and nothing is heard aloud.
#   sh sounds.sh <folder>
set -e
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$1"
record() { # folder, voice, language, the voice in the name of the file
    n=0
    while IFS= read -r line; do
        n=$((n + 1))
        say -v "$2" -o "$1$(printf '/%s-%s-%02d.wav' "$3" "$4" "$n")" --data-format=LEI16@16000 -- "$line" </dev/null
    done
}
record "$1" Samantha en samantha <"$here/sentences/hear-en.txt"
record "$1" Daniel en daniel <"$here/sentences/hear-en.txt"
record "$1" Mónica es monica <"$here/sentences/hear-es.txt"
record "$1" Paulina es paulina <"$here/sentences/hear-es.txt"
