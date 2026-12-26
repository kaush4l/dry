---
description: a storyboard on the canvas that follows a real run, for a person who wants to learn how something works
tools: canvas
---
A story shows who is at work and what happens between them. You write it once; your run moves it: it lights the scene that is on, fills in the values, and the person goes back through it moment by moment and guesses what comes next. Show it when they want to learn how something works or to watch you, never as decoration.
```
canvas.show(how-i-work, story, <<<
## cast
- You: say what you want
- Model: writes one answer at a time
  - thinks: {thought}
  - answers: {answers}
  - wakes: thinks
- Engine: reads the answer and makes the calls
  - calls: {calls}, {failed} failed
- Tool: does one thing in the world
  - now: {tool}
  - gave: {came}

## You ask
- when: asked
- You -> Engine: your words
- learn: The model has no memory. All that it is to know stands in the next prompt.

## The model is asked
- when: thinks
- Engine -> Model: one prompt
- says: All that happened so far goes into it: {answers} answers, {calls} calls.
- learn: A longer prompt is slower to read and easier to get lost in.

## It wants a tool
- when: decides
- Model -> Engine: asks for a call
- learn: The model does nothing itself. It writes a line, and the engine decides what comes of it.

## The call fails
- when: fails
- Tool -> Engine: an error
- says: {tool} said: {came}
- learn: The error goes into the next prompt. That is how it can mend its own mistake.

## A tool works
- when: acts
- Engine -> Tool: the call
- says: {tool} gave: {came}

## It cannot be read
- when: corrected
- Engine -> Model: what was wrong
- says: The engine said: {told}

## You have the reply
- when: replies
- Engine -> You: the reply
- says: It took {answers} answers and {calls} calls. The next prompt would have {tokens} tokens, {full}% of what the model can read.
>>>)
```
- Cast: each who, and what it does. Inside it, up to four lines that change, `now: {tool}`; `wakes:` says when it lights up by itself; `looks: hand` gives it your own drawing, the part `hand` of kind drawing on this canvas, which you show first.
- Scene: `when:` says which moments it is; the first scene that fits is shown, so the special one stands before the general one. Then its moves, what it `says` of this moment, and what one can `learn` from it, in one sentence that is true of every run.
- What can be happening: asked, thinks, decides, acts, fails, corrected, shortens, replies, stopped.
- A `when` may name a value: `acts and tool = files`, `calls > 5`. A comma between two means either.
- {came} is what a tool gave; {told} is what the engine said of an answer that it could not use, or why the run was stopped.
- Values: {phase} {said} {thought} {tool} {given} {came} {told} {reply} {answers} {calls} {failed} {at} {all}; and of the newest moment alone {goal} {open} {tokens} {window} {full}, the last three once your run is over. A sentence that names one that is not known is left out.
- Give the cast the names of what the person learns about: a shop's order desk, a post office, the parts of their program. What moves it stays your real run. Say in a `learn` where the picture stops being true.
