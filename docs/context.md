# What a model is sent, and how it keeps its own context

2026-12-24. The person's words: *let's give a self-context management technique where we can open the skills and close them
… and give the model a choice to decide what it wants to do … we want the history to have only the last [actions] that can
hold … the first tool call it's expected to do is write a goal for itself and open all of the relevant skills it might need.*

## 1. How it works

```text
 you ask ──► # Asked      your words, as you said them
                │         # Tools has three things: goal.write, skills.open, reply. # Skills has a line for each skill.
                ▼         1st answer, two calls or more: goal.write(what is to be there), skills.open(theme)
             # Goal       stands in every prompt ◄──────────────── written again: what was found out, what comes next
                │                                                              ▲
                ▼                                                              │ "After this answer your oldest
             # Open       each open skill: its text and its tools              │  call leaves # Done so far"
                │         what is shown of the app, the folder, its open files │
                │         the long results of the last calls                   │
                ▼                                                              │
             # Done so far   the last 5, 10 or 15 calls, a line each ──────────┘
                │            older ones leave; the file keeps them: history.read(12), of the skill look-back
                ▼
             reply ─────► the goal is cleared, every skill and file is closed, what was done leaves the prompt
                          what you said and were told stays, under # Said before
```

- **A skill brings tools.** Its file names them, `tools: files, terminal.run`. They stand under its text while it is open, and
  go when it is closed. What is not open takes one line of the prompt, with the tokens that opening it takes.
- **A question that needs no tool** is answered at once, with no goal.
- **A call to a tool that is not open** is not lost. The engine opens the skill that brings it and makes the call. If a value is
  missing or wrong, it opens the skill, does nothing, and says which value.
- **What is long is not in the row of calls.** A line says what was called and where the result stands; the result stands once,
  under `# Open`, and can be closed by its number.
- **When there is no room,** the engine closes something itself before it refuses: results that were read, then the skill and the
  file longest without use, then the oldest calls down to 5. It says so once, and the model can open them again.
- **`# Now`** says what holds at this moment and what can be done now. A sentence for a moment stands there only at that moment.
- **The goal waits** while a reply ends with a question. The next prompt says that it is from before.
- **An agent that works for another** gives its reply on. All else that it had is gone from its prompt.
- **Nothing is erased.** What leaves the prompt stays in the agent's history on disk.
- **What the model thought** is kept and shown to you. It is not sent back.

- **What you say while it works** stands with its next call: a direction. The model writes the goal anew with it, or
  `goal.write(no change, because …)`. A reply that was written before it read your words is sent back once.

**A model that is held open** (a program with a `session:` line, [models-page.md](models-page.md)) keeps what it was told
itself. The engine, its rights, its history and its goal are the same; only what is sent is less:

```text
 the first call ─► instructions · tools · all of the prompt as above
 each after it  ─► what its calls gave · what you said · what is open and is another now
                        │
 25 answers, or 60% full ─► "write your goal now" ─► the goal is written ─► that session ends, a new one begins
                                                                            with the prompt as above, as short as the first
 a crash, a stop, the app started again ─► the same session is gone on with by its name, and told what it had not read;
                                           where it is gone, a new one begins with the prompt as above
```

So the prompt stays short by the goal in both ways, and no work ends because it is long. All the agent's tools are named to a
session from its beginning, and opening a skill tells its text alone: another list of tools would make the server read all of it
again. What each call took is kept with it (`took` in the trace): tokens read, those kept from the call before, tokens written,
seconds to the first word and to the last, how full the model is, and how full your plan is where the server says so.

**Which agents.** All that ship, but for the super agent, by the line `tools: by skill` in their file. An agent of yours from
before has its tools in every prompt, as it always had, and its skills bring it none: opening a skill never gives a right. With
that line in its file it works in the new way. A skill gives only what the agent's own file lets it have (`without:` takes away
from both), and what you have to allow is asked as before.

It is one engine for every window. All of it is reckoned from how much the model can read; no line of code asks which model
it is. The numbers and sentences are in [cycles/request.md](../crates/chat/shipped/cycles/request.md); what each does is in
[lifecycles.md](lifecycles.md), section 2.

## 2. How the room is shared out

```text
 the window   ├────────────── the prompt, at most 73% ──────────────┤── the answer, 24% ──┤ spare
              │ instructions, tools, skills, form, asked, goal      │
              │ what is open: skills, files, results                │
              │ what was said and done: what is left, at least 20%  │
```

| the window | a prompt at most | an answer at most | one message at most | the goal at most | said and done at least | calls |
|---|---|---|---|---|---|---|
| 8,192 | 5,980 | 1,966 | 1,228 | 983 | 1,638 | 5 |
| 32,768 | 23,920 | 7,864 | 4,915 | 3,932 | 6,553 | 10 |
| 65,536 | 47,841 | 15,728 | 9,830 | 7,864 | 13,107 | 10 |
| 131,072 | 95,682 | 31,457 | 19,660 | 15,728 | 26,214 | 15 |

An answer is never longer than the model's own setting (4,096 as shipped).

What the model has not read yet stands there in any case, however many calls it made at once.

**What the first prompt takes**, in tokens as the model on the device counts them, with three of your words in it. In the second
pair every skill of the agent is open at once, which no work needs; there are more of them now, and each has its tools.

| | the first prompt: before | now | every skill open: before | now |
|---|---|---|---|---|
| agent builder | 3,511 | 722 | 7,378 | 5,452 |
| chat | 2,709 | 707 | 5,574 | 9,607 |
| lead | 3,600 | 658 | 7,981 | 5,846 |
| role app | 1,526 | 523 | 3,494 | 3,525 |
| role builder | 5,804 | 631 | 5,622 | 4,125 |
| role designer | 1,760 | 551 | 3,022 | 2,257 |
| role tester | 1,814 | 509 | 1,839 | 1,602 |

With 8,192 tokens chat can not have all of its skills open at once: the engine closes those longest without use. The super agent
is as it was.

## 3. What was measured

### The first prompt with three things, 2026-12-25

One run each on made-up tasks, judged by a program that runs or reads what was made:

| | task | right | prompts | longest | calls | the model took |
|---|---|---|---|---|---|---|
| Muse, 131,072 | note | yes | 4 | 1,441 | 5 | 37 s |
| | clock | yes | 6 | 1,453 | 7 | 57 s |
| | lines | yes | 3 | 1,829 | 5 | 35 s |
| | "Make the app dark and green." | yes | 10 | 1,637 | 11 | 70 s |
| | mend, nine programs | yes | 37 | 5,877 | 58 | 806 s |
| Sonnet | clock | yes | 4 | 1,337 | 7 | 12 s |
| | "Make the app dark and green." | yes | 4 | 1,561 | 6 | 19 s |

The first answer of every one of them wrote the goal and opened a skill.

**The small model of macOS (8,192 tokens)** shows what our texts leave unclear.

- **The first answer alone,** ten small requests. Right is: the goal written, the fitting skill opened, in a form that can be
  read; for a question, the reply alone. Before 2 of 10; with the three things and their first texts 0; with the clearer texts and
  a more patient reader 8. On twelve other requests, which the texts were not tried on, 12; Muse too 12.
- **Whole tasks** did not get better. Before: three runs of each, the note right in 1 of 3, the clock and the lines in none.
  With the last texts four runs were finished (the note twice, the clock and the lines once) and none was right; the rest were
  stopped, so this says little of how often. Its prompts are shorter: 5,919 tokens the longest before, 2,304 now.

What was mended after its mistakes, for every model:

- The moment's sentence says which calls the answer has, and in which order. "Use the skills you need" had been answered in words.
- `think …` and `act call(…)` without brackets are read, and texts in single quotes.
- A file that was there and never opened is opened first, and not written over.
- A change whose old text is not in the file opens the file.
- A skill that is open says so, and that its tools can be called: Muse too had opened one thing five times.
- A long text in the list of what was done was `<<<9 lines>>>`. The model wrote that into a file. "(9 lines left out)" made it
  write its right program again. It is "(all 9 lines)" now, and as an input it is refused.
- Two texts in quotes where one belongs are told back, and not written as one.

What it can not do, and no text of ours changed: it writes an invented answer into its goal and its files before it has looked,
says what a tool gave wrongly, makes a call again that has just failed, and says that it is done when it is not. So it fits the
first answer, or one small step that is checked, and not a task of several steps.

The Mac was in low power mode and other work went on: compare seconds within one row only.

What follows is of 2026-12-24, before skills brought tools.

Three long tasks and three small ones ([trials/long.py](../crates/chat/trials/long.py)), each with a judge that runs what was
made. A run is right or wrong by that judge alone; one that a clock ended counts as not tried. The judge of `stock` refused one
right list since a colon stood after the name; it was mended, and every kept `stock` was judged again.

- **trail:** 27 notes, one call each; at the end, four facts, some told in the first notes. Only a goal can carry them.
- **mend:** nine programs with one mistake each, and a list of what was wrong.
- **stock:** a program in four requests; a wish of the first request holds for all.
- **note, clock, lines:** one of these steps alone.

**Three models:** Muse, 30 billion, on this computer; the small model that macOS brings, 8,192 tokens; and Claude Opus 5.6 and
Sonnet 5.6, to tell what the engine and the prompt allow. Claude's own program puts some 3,600 tokens of its own before
ours, and does not take a longest answer.

### How many actions: 5

| window | actions | trail | mend | stock |
|---|---|---|---|---|
| 8,192 | 5 | Opus right | Sonnet right | Opus right |
| 8,192 | 10 | Opus, Sonnet, Muse right | Opus, Sonnet right | Opus, Sonnet right |
| 32,768 | 5 | Opus, Sonnet, Muse right | Opus, Sonnet, Muse right | Opus, Sonnet, Muse right |
| 32,768 | 10 | Muse right | – | – |
| 32,768 | 15 | Opus, Sonnet right | Opus, Sonnet right | Opus, Sonnet right |
| 65,536 | 5 | – | Muse right | Opus, Sonnet right |
| 65,536 | 30 | – | Muse right | Sonnet right |

Each is one run. **All that ended were right, so the smallest number was taken.** It is enough since the goal carries what is
found out, and what the model has not read stands there whatever the number. With 5, the trail took 16 to 19% fewer tokens
than with 15; for the other two tasks it went either way.

| the same task at 32,768 | actions | prompts | tokens sent | longest prompt | looked at again |
|---|---|---|---|---|---|
| trail, Opus | 15 / 5 | 29 / 29 | 143,019 / 119,569 | 5,826 / 4,494 | 0 / 2 |
| trail, Sonnet | 15 / 5 | 29 / 29 | 139,478 / 112,979 | 5,639 / 4,057 | 0 / 0 |
| trail, Muse | 10 / 5 | 31 / 29 | 125,376 / 100,860 | 4,543 / 3,657 | 0 / 0 |
| mend, Opus | 15 / 5 | 12 / 20 | 55,356 / 84,418 | 5,569 / 5,075 | 0 / 0 |
| mend, Sonnet | 15 / 5 | 18 / 14 | 76,274 / 56,637 | 4,923 / 4,399 | 2 / 1 |
| mend, Muse, at 65,536 | 30 / 5 | 22 / 9 | 122,609 / 34,831 | 6,609 / 5,219 | 0 / 0 |
| stock, Opus | 15 / 5 | 37 / 42 | 476,965 / 519,934 | 19,655 / 19,900 | 13 / 15 |
| stock, Sonnet | 15 / 5 | 50 / 42 | 548,028 / 397,168 | 14,798 / 13,109 | 12 / 13 |
| stock, Sonnet, at 65,536 | 30 / 5 | 53 / 64 | 647,623 / 720,268 | 19,840 / 16,141 | 18 / 14 |

"Looked at again" is a file or a note opened a second time, more than five calls after the first.

**Before this work,** Muse too did trail and mend right at 8K, and mend at 64K: 93,954 tokens for the trail, 100,989 now with 10
actions. For Muse on these tasks nothing was gained in right answers. What is new is that no prompt can be too long, that it holds
what the model chose, and that the goal can be seen.

### What was thought, sent back or not

Sonnet at 8,192: right both ways, trail and mend. Sent back, the trail took 145,920 tokens instead of 104,734, the mend 52,697
instead of 55,296. So it stays `off`.

### Three lengths of instructions and tools

Sonnet at 8,192, each task once:

| | short | bare |
|---|---|---|
| trail | right, 104,734 tokens | right, 86,117 |
| mend | right, 55,296 | right, 47,976 |
| stock | right, 532,196; 71 looked at again | right, 424,566; 58 looked at again |

`bare` was as good for Sonnet. `short` stays: no other model was asked for the long tasks with `bare`, and a weaker one may need
the sentence that says what a tool does. In a small window more room for the files is worth more than more words about the tools.

### The small model on the device

**What it is for:** a base line, and a fallback. If a hard call ever needs a model call of its own, a very small and bounded piece
of work can go to it. It does not do what Muse and the other models do: it is never super agent, maker or tester, it is given no
task of several steps, and nothing in the engine is tuned for it. No such hand-over is built. What follows is the measure behind it.

The small tasks only, three runs each, instructions and tools whole (the form that did best before). At most 60 answers a run.

| | our form of an answer | the server's own calls |
|---|---|---|
| note | right 2 of 3 | right 3 of 3, but it told the person only once |
| clock | right 0 of 3 | right 0 of 3 |
| lines | right 0 of 3 | right 1 of 3 |
| calls written wrong | 39 of 377 | 9 of 490 |

**Why it fails is not the prompt's length:** none was longer than 5,815 tokens of 8,192.

- It does not take in what it reads. Told that the first line of `clock.py` says what the program should do, it set out to
  change that line, and never compared the code with the test.
- It says that work is done that no tool showed: `lines.py` ended with an error, and it replied with the name of a file.
- It makes the same call again and again, also when told that nothing new came. With the server's own calls it opened and closed
  files until the 60 answers were over, and called `reply` in one run of nine.
- Our form costs it one call in ten, mostly long texts between quotes. With the server's own calls few are wrong, and the
  clock is not mended either. So the form is a part of it, not the cause.

What it did do is a single step: running a command and writing down what it says.

### What was the engine's fault, and is mended

- After the call that cleared the goal (gone since) the work left the prompt before the reply: the model saw nothing of it and began again, three times over.
- A reply written beside other calls went out before the model had read what they gave.
- A result that the model made up after a call was read as part of the call.
- Tools were listed as `.write(…)` under `files`; models wrote `write(…)`, `files(write(…))` or `skill.open`. Now they are listed as
  they are called.
- Closing a file that was not open said "closed", so a model could go on closing. Calls that take turns were not told as repeated.
- The question for a summary was not counted, and could be longer than the window.
- A call of a tool that an artifact has not is answered with those that it has.

### Whose form a call has: ours, or the server's own

A server that speaks the common chat API can be given the tools as tools, and gives the calls back as data. Asked by hand, the
one on this computer does so for Muse: several calls in one answer, dotted names, kinds and choices kept, and a file's text with
quotes, backslashes and tags to the letter. It adds some 460 tokens of its own to say how a call is made.

Three tasks with Muse, one run each and form, one at a time:

| | our form | the server's own |
|---|---|---|
| lines | right; 5 prompts, 12,878 tokens | right; 9 prompts, 30,127 |
| clock | right; 6 prompts, 15,826 | right; 10 prompts, 34,778 |
| mend | right; 6 prompts, 24,136 | right; 32 prompts, 206,729 |
| calls written wrong | 2 of 37 | 0 of 63 |
| stopped by itself | 3 of 3 | 3 of 3, but it tried what was done again first, up to five times |

**So our form stays what nobody has to choose.** The server's own had no call wrong, and yet did worse. In `mend` its first mends
had left the prompt, it had not written them into its goal, and it took the nine right programs for wrong ones: it changed them
again, and its list tells of faults that were never there. The judge counts the lines, runs the tests, and called that right. With
our form the list was true.

- One run each: enough to see a difference of eight times, not a small one. Other models were not tried, nor the other two kinds of
  API with a real server.
- The first two runs of the server's form were made before two sentences were added to its prompt: that the person is to be answered
  once the history shows it done, and that what stands there was done by the model itself. Asked single questions from those
  runs where the work was done, it replied 12 of 12 times with them, and 1 of 12 without. `mend` was run with them.

**How it is chosen.** On the page Models, under what a model has set: *How it calls a tool*, `words` or `tools`. With `tools`, its
server is asked with one small tool, once; if it takes it, `takes_tools: yes` is written into the model's file, else `no`, and
words are used. A program always gets words. Then the tools stand beside the prompt and not in it, are counted into its length, and
the page of a prompt shows them. Whatever the form, a call is kept in the history in one way, so a chat goes on when it is changed.
The engine of the instances reads and writes a server's calls with the same code ([crates/calls](../crates/calls/src/lib.rs)).

**One prompt, not a row of messages.** The other way is to send each call and its result back as a message of its own. The same
eight points of those runs were asked in each way, three times: the next step was nearly always the same while there was work to do,
and with the work done the messages cleared the goal at once, 12 of 12, where the one prompt with the two sentences replied. As nothing was gained, it
stays one prompt: what stands in it, and what leaves it, is then dry's to say, to the last word.

### Looking again and again

A tool says of itself whether it changes something, only looks, or only tidies the prompt. A look is always really made, so that
what somebody else changed is seen. When it gives what it gave before, with nothing changed since, its result ends with *(Read
already, and unchanged since.)* After 10 looks (`looks`) with no change that worked in between, the model is asked for the next
change, or for "not possible, because …"; after 10 more, again. Nothing is held back and no run is ended by it. A command is
always run, and starts the count anew when it worked.

In the six runs above the count never came to 10. That the sentence helps a model that goes on looking was not measured; tests with
made-up answers show only that it is said, and when.

## 4. What is not known

- **128K, 256K and 1M were not tried with a model.** Tests with made-up answers show only that the same sums hold there. The same
  goes for 16K.
- Each long run was made once for each model and number: enough to see that none fails, not to tell small differences.
- More than 5 actions was not better in these tasks. Larger windows have more all the same (10 from 32,768 on, 15 from 131,072), as the
  person asked for: there it costs little. Your own `cycles/request.md` can set another number.
- Muse was not run on stock with more than 5 actions, and no run of it with 15 ended.
- With 5, one action leaves at nearly every step, so a server that keeps the last prompt reads the history again each time. What
  that costs in time was not measured.
- How often the small model fails at a bounded piece of a call: eight such steps were right, each with one text
  ([baseline.md](baseline.md)).
- Text between quotes that has both real line ends and written ones (`\n`) is written as it stands. Only the small model did this.

To try it again: `crates/chat/src/trial.rs` says how, at its top.
