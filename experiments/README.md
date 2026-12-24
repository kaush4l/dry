# Experiments

What is tried here before it may enter the app. Each folder is a Cargo workspace of its own, and the app
does not know it is there. A piece moves in when its line under "before it moves" is true; then its folder
goes, in the same change.

## senses: what the app can take in and give out

`senses/channels` is one table of channels (`table.rs`) and one trait (`Sense`: its name, its state now, one
use of it). Another channel is one more row and one more `Sense`. The state is asked of the system each
time, and asking opens no device and makes no question appear.

| to see it | |
|---|---|
| in a browser | `sh senses/browser/build.sh`, then `python3 -m http.server -d senses/browser/dist --bind 127.0.0.1 8791` |
| on a Mac | `open "$(sh senses/mac/app.sh)"` |
| the browser check | `node senses/browser/check.mjs` (its own headless Chrome, fake devices, stand-ins for the clipboard and notices) |
| the Mac check | `open -W "$(sh senses/mac/app.sh)" --args --silent-check <folder>` (only what needs no permission and no sound) |

| channel | browser | Mac |
|---|---|---|
| own window | not possible for a document; a canvas can be read by the page that draws it (not tried here) | works, no permission |
| screen | works, the person picks each time | built, waits for Screen Recording |
| camera | works | built, waits for the first Try |
| film | works | left out: no model here takes video |
| microphone | works, with a level meter | built, waits for the first Try |
| file, paste | work | file not tried yet; paste works |
| place | works | left out: no use named |
| copy | works against a stand-in | works |
| notification | works against a stand-in | built, waits for the first Try |
| speech | works | works into a sound clip; aloud not tried yet |

**Before it moves:** the owner has pressed every Try that waits, on a Mac and in an ordinary browser window.
`own window` waits for nothing but a look at the app's own GPUI window.

## hands: see, act, see again

`hands/core` is the loop, the rules and the log, with nothing that can press a key. `hands/mac` and
`hands/browser` each give it a body.

| to see it | |
|---|---|
| on a Mac | `open "$(sh hands/mac/app.sh)"` |
| the Mac check | `open -W --stdout out.txt "$(sh hands/mac/app.sh)" --args --check <folder>` (only its own sample window) |
| the model's try | the same with `--trial <folder> 10 picture low 0` |
| in a browser | `sh hands/browser/build.sh`, then `python3 -m http.server -d hands/browser/dist --bind 127.0.0.1 8792` |
| the browser tests | in `hands`: `cargo test -p hands-browser --target wasm32-unknown-unknown` |

- **In a window of this app:** works, with no permission, and even when the window is behind others.
- **In another app:** built, waits for Accessibility and Screen Recording. No event has been sent to another app.
- **In a browser:** only in the page's own preview. A page can see or press nothing outside itself.

"Type hello into the Name field, then press Save", by the local model (Muse-Glimmer-1.5-30B, which sees pictures),
on ten sample windows, each laid out another way (2026-12-23, the model shared with other work that night):

| it is given | thinks | right | seconds each |
|---|---|---|---|
| a picture | low | 10 of 10 | 72 |
| a picture | not at all | 10 of 10 | 55 |
| the elements | low | 10 of 10 | 34 |
| the elements | not at all | 10 of 10 | 20 |

The task is an easy one: these say the loop and its places are right, not how the model does on a crowded window.

What it keeps to: nothing until an app is listed; one press by the person for each session; never a password
field, the settings, a terminal, an editor with a terminal in it, a password keeper, or a window that speaks of
payment; a red line around the window while it works; Escape stops it before the next single key; every action is
written down, and a log that cannot be written stops it.

What it does not do yet: ask before a press that cannot be taken back (Send, Delete). "Payment" is known by a
few English words, so the list of apps is the true guard.

**Before the part for its own windows moves:** a try on the app's GPUI window, whose elements have to be
readable. **Before the part for other apps moves:** the owner's own try, Escape included, and the question before a
press that cannot be taken back.

## talk: talking while the agent works

What is said while an agent works goes into an inbox that it reads before its next action; the status line is
made by code from what the engine knows; a second, light request can answer for it. The design, what was
measured and the order to build it in: `docs/full-duplex.md`. How to run it: `talk/README.md`.

**Before it moves:** the owner has said yes to the inbox. The voice also waits for a try with a real microphone
and speaker: without echo cancelling it would interrupt itself.

## models: hearing and speaking with models inside the program

Whisper base (8 bit) and Kokoro run in RTen, on a Mac and in a page, with the real files. On the Mac words come 0.2 s
after a short sentence and sound 0.4 s after the text. English is heard well; Spanish well enough in clean sound (7
words in 100 wrong), not with noise. A page on one thread hears in about 2 s and speaks a little slower than speech.
The plan: `docs/models.md`. All numbers, and how to run it: `models/README.md`.

**Before it moves:** the owner has listened to the voice in both languages; Spanish from a real person was tried, also
with a larger Whisper; and a laptop's and a phone's numbers are in.
