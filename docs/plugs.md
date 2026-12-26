# Plugs: your own model that listens or speaks

A plug is a program of yours that turns sound into words, or words into sound. The app starts it when it is needed, sends
it sound or words, and plays or shows what comes back **while it is made**. The app knows no plug by name, and no setting
of one: the plug says itself what it is and what can be set of it.

No model comes with the app this way. What is here is the abstract, and one small example of each kind with no model in it:
[crates/plug/src/bin/dry-plug-example.rs](../crates/plug/src/bin/dry-plug-example.rs).

```text
            your program (a plug)                       the app
 ┌───────────────────────────────────┐   ┌─────────────────────────────────────────────┐
 │ impl Listens                      │   │ microphone ─► LiveBy ─► the box you write in │
 │   begin(options)                  │◄──┤                 words that may change,       │
 │   take(sound)  ──► words          ├──►│                 then final ones              │
 │   end()        ──► the last words │   │                                              │
 ├───────────────────────────────────┤   ├─────────────────────────────────────────────┤
 │ impl Speaks                       │◄──┤ a reply, sentence by sentence                │
 │   say(words, options) ──► sound   ├──►│ SaysBy ─► loudspeaker, from the first piece  │
 └───────────────────────────────────┘   └─────────────────────────────────────────────┘
```

## Write one

```rust
use dry_plug::{Listens, Options, Words, listens};

const ABOUT: &str = "Hears English.

## model
- name: My ears
- role: listen
- runs: plug

## parameter
- key: beam
- name: Care
- about: More is slower and more exact
- kind: number
- least: 1
- most: 8
- step: 1
- default: 4
";

struct Ears { /* your model */ }

impl Listens for Ears {
    fn begin(&mut self, options: &Options) -> Result<(), String> { /* options["beam"] is 4.0 */ }
    fn take(&mut self, sound: &[f32], tell: &mut dyn FnMut(Words)) -> Result<(), String> { /* tell(Words { … }) */ }
    fn end(&mut self, tell: &mut dyn FnMut(Words)) -> Result<(), String> { /* the last words */ }
}

fn main() -> std::process::ExitCode {
    listens(ABOUT, 16_000, || Ears::load())
}
```

One that speaks has a single function, `say(words, options, give)`: call `give` with each piece of sound as soon as it is
made, and stop when it answers `false` (the person interrupted).

## Use it

1. `my-ears about > models/my-ears.md`, in the folder of what is yours (`personal/`, or `state/` where there is none). The program writes its own file, with the line that runs it.
2. Pick it on the page **Models**. The page shows the line first. **To pick it is your yes to run that very line**; when the
   file names another line later, it is not run until you pick it again.

## Settings belong to the model

Each `## parameter` becomes a control on the page Models, checked by its kind (`number`, `one-of`, `switch`, `voice`,
`words`). What is set goes to the plug as `options`, by the plug's own keys, with `language` beside them. So voice, speed,
tone or a format is one more block in the plug's file, and no line of the app.

## What happens when

| | |
|---|---|
| **Loading** | at the pick, or at the first use. After 2 minutes with nothing asked it is ended, and its memory is free |
| **Slow** | sound that comes while `take` works is given together the next time |
| **Interrupted** | `give` answers `false`; what is still made is not heard |
| **Failed** | an `Err(sentence)` is shown to the person, and the plug can be asked again |
| **Crashed, or silent for a minute** | it is ended, and started again at the next use |

## In another language

The crate only writes and reads messages, so any language will do. A message is one line of JSON; one with `"bytes": n`
is followed by `n` bytes of sound: 16 bit, one channel, low byte first. The program is run with `serve` after its own
arguments. Its standard output is for messages alone; notes go to standard error.

| the app writes | the plug answers |
|---|---|
| (it was started) | `{"is":"ready","rate":16000}` |
| `{"do":"begin","options":{…}}` | |
| `{"do":"sound","bytes":n}` | `{"is":"words","words":"…","final":false}`, whenever there are some |
| `{"do":"end"}` | the last words, then `{"is":"done"}` |
| `{"do":"say","n":1,"words":"…","options":{…}}` | `{"is":"sound","bytes":n}` for each piece, then `{"is":"done"}` |
| `{"do":"stop","n":1}` | nothing: that `say` ends early, with its `done` |

Anything that fails is answered with `{"is":"failed","why":"…"}`. When its input ends, the plug ends.

## Where it runs

On a computer: on a Mac with the app's own microphone and loudspeaker. Those are not built yet for Linux, Windows and the
iPhone, so there a plug is heard and spoken to from a browser's page alone.

A page in a browser starts no program. One that is paired with a computer has that computer's ears and voice:

```text
  the page                                                    the computer (src/serve/voice.rs)
  GET  /v1/voice        ─────────────────────────────────►    who is picked there to listen, and to speak
  POST /v1/voice/ready  ─────────────────────────────────►    both are read into memory, before the first word
  microphone ─► POST /v1/voice/hear, 8 times a second ──►     Listens ─► the words so far, in each answer
  a reply's sentence ─► POST /v1/voice/say ─────────────►     Speaks  ─► sound, heard from its first piece on
  Stop, or the page goes away: the request is ended ────►     nothing more of it is made
```

- Pick the plug on the computer itself (the page Models, or `dry call set_voice '{"listen": "my-ears", "speak": "my-voice"}'`).
  That is your yes to its line. A page names no program and picks none there.
- Only a page with the remote control may use them (`dry pair --control`): a plug is a program that runs as you.
- One page at a time is listened to.
- Where the computer has none, or none for the language, the page uses the browser's own, as before.

## What this was learned from

RealtimeSTT and RealtimeTTS (Python) have one small class that every engine fills in, and a pipeline around it that
knows none of them. Kept from there: the two sides are separate; an engine's own options are a plain map that the
pipeline hands on unread; an engine may stream; stopping is asked between pieces. Different here:

- **The list of engines is not in the code.** Theirs is a table of names and classes; here a file in your state names it.
- **An engine describes its options**, with bounds and a default, so a page can draw them. There a caller has to know them.
- **An engine is a program of its own.** One that crashes, or needs libraries that do not fit the app's, cannot harm it, and
  its memory is free when it ends.
