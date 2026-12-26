# The floor: what a very small model can be handed

2026-12-24. The person's words on `fm`, the model that comes with macOS: *it was a base line. It is only a fallback model if
we ever decide, complex tool call require a model call of its own, we can pass the very small and bounded tasks to this.*

So this measures no agent. It is eight steps, each **one question and one answer that code judges**.

```sh
TRIAL_PROGRAM='fm respond --no-stream --greedy --model system' TRIAL_TIMES=3 cargo test -p chat small_steps -- --ignored --nocapture
```

Without `TRIAL_PROGRAM` it asks the model on this machine. A program that is not on the computer is not tried, and that is
said. The steps are files, [trials/small-*.md](../crates/chat/trials): a question and what is right. A new one needs no code,
only a line in the judge's own test ([trial/small.rs](../crates/chat/src/trial/small.rs)).

## What came of it

| the step | fm, 3 times | Muse, once | Sonnet 5.6, once |
|---|---|---|---|
| `pick`: the one tool of five that fits | 3 of 3 | right | right |
| `fill`: the five values of one call, from a sentence | 3 of 3 | right | right |
| `mend`: one call that was written wrong | 3 of 3 | right | right |
| `line`: what an output says, in one short line | 3 of 3 | right | right |
| `yes`: yes or no from a short text, where it is yes | 3 of 3 | right | right |
| `no`: the same, where it is no | 3 of 3 | right | right |
| `value`: one value out of a text | 3 of 3 | right | right |
| `none`: a value that is not in the text | 3 of 3 | right | right |

With `--greedy`, as its preset has it, `fm` gives the same answer each time, so three times is hardly more than once. Without
it, three more runs were right too, all 24 answers. A call is read as the engine reads one, and compared value by value.

## Which of these fm can be trusted with

**All eight, asked like this:** the question alone, under 200 words, the form of the answer shown, and code that checks what
comes back before it counts. Where the check fails, the larger model does it.

**Not more than that.** Each step was tried with one text. This shows that the floor is there, not how often it gives way with
other texts.

**In the chat it is not to be trusted.** The same `fm`, as the app's chat, was asked "What is 17 times 3? Say the number only."
It wrote the answer down as its goal, opened a skill, wrote the same goal again, and never replied: it was ended after some ten
minutes, and a second time after 25 seconds. The prompt was 2,100 tokens and then some 4,300, of the 5,980 it may have, so it
was not the length. Asked the bare question it says 51. Its three small tasks as an agent are in [context.md](context.md).

## Where a fallback would go in

It is not built. If it is ever wanted:

- **What:** a call that could not be read. Today the engine sends it back to the model that wrote it (`ask` in
  [react.rs](../crates/engine/src/react.rs)). There, the call, its error and the tool's arguments would go to the small model
  as one question, as `mend` has it.
- **Who:** another `Inference` beside the engine's own, given by the app. A program is one already
  ([program.rs](../crates/engine/src/inference/program.rs)).
- **The check** is the engine's own reader. What still cannot be read goes back to the larger model, as today.
