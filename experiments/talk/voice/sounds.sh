#!/bin/sh
# Makes the sound files the voice trials hear. `say -o` writes a file; nothing is played.
# [[slnc 800]] is a pause of 800 ms in the middle of a sentence: a person who thinks.
cd "$(dirname "$0")" && mkdir -p sounds bin
n=0
for voice in Samantha Daniel Karen; do
  while IFS= read -r words; do
    n=$((n + 1))
    say -v "$voice" -o "sounds/$(printf %02d $n)-$voice.wav" --data-format=LEI16@16000 "$words" < /dev/null
  done <<WORDS
How far are you?
Leave out the garden, I do not need it.
Is the delta note done yet?
From now on [[slnc 800]] write the summaries in capital letters.
Can you tell me [[slnc 600]] what is left?
That is enough, stop there.
WORDS
done
