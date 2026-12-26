# The super agent

2026-12-23, the person's words: *keep the chat page, it points to every setting and engine we have. Beside it a super
agent page: every task or long quest is given there. It observes the loops, nudges them in the right direction, and
takes approvals from me. **Take as little human attention as possible.** It judges the progress, gathers evidence, and
puts forward exactly what I need to know: in a nutshell, a dive, a deep dive. One model for the whole app; an agent may
be pinned to its own; the super agent may choose the sub-agents and the models that run them.*

The idea of attention as the thing to save is from the
[DSH super agent prototype](https://github.com/deepseek-ai/dsh-superagent-prototype) (MIT). Ideas are taken, no code.

Since 2026-12-25 it is an endless session that has features made by others: a **mission**. The quests, their jobs and
their shapes of work, which this page told of before, are gone from the code. Those that were kept still open, and nobody
works on them. How each part goes, and which line changes it, is in [lifecycles.md](lifecycles.md), sections 13 and 14.

## 1. Two pages, two uses

| | Chat | Super agent |
|---|---|---|
| for | working with one agent, step by step, and seeing all of it | handing work over, and getting it back done |
| you talk with | the agent you pick: chat, builder, developer, your own | one agent, whatever the subject; and whoever works for it, by name |
| it shows | prompt, tools, files, terminal, settings: everything | what needs you, who works on what, what came of it |

## 2. The whole of it

```text
  you ── a few words: what you want ──► super agent ── goal, ideas, what comes next: the mission's own file
   ▲        and at any time: say, answer,  │   ▲
   │        stop, go on                    │   │ calls back, once: done, stuck, asks
   │ a question, only when nobody          ▼   │ a status every so many calls; the work goes on meanwhile
   │ else can answer it                  lead, one for a feature ── its steps, each with its proof
   │                                       │   ▲
   │                                       ▼   │
   └───────────────────────────────── worker, one for a step, in a copy of the folder
                                           its reply ─► the proof ─► joined ─► the proof again ─► committed there
```

- **It has no end of its own.** When all its ideas are made and seen, it waits for you with up to three proposals. A word of
  yours, and it goes on. No number of steps ends it, nor anyone who works for it.
- **It is in files alone**, `missions/{name}.md` and a chat for each who works. So it goes on where it was after the app was
  closed or ended in the middle, and it is the same with a window and under `dry serve`.
- **A callback comes once.** What one says to another is written in the mission's record first, and given with the next model
  call of whom it is to. Whoever waits asks no model, and is woken by it.

## 3. Who works

| role | does | can call, beside its skills |
|---|---|---|
| **super agent** | direction, what comes next, with which model; looks at what came; tells you little | `mission`, `agent`, `health`, `ask` |
| **lead** | plans one feature in steps, has them made by workers, makes only the small ones itself, answers for the whole | `pad`, `agent`, `health`, `status`; it replies `ask:` with a question |
| **worker** | makes one step in a copy, and shows that it works | `status` |

Each is a file, `roles/{name}.md`: its skills, its model, its words. The tools of a skill come when it is opened. Which model
each has stands in its file or is picked by who makes it, from those the maker may use; else it is the app's one model.

**Nobody gives more than they have.** A lead or worker has at most what its role's file had when you began the mission. A
file that has more by now gives nothing more to it. One sees and directs only those it made itself.

## 4. Watching, and directing

- **By count:** after 15 model calls, or as many as its maker said, one who works is asked how it stands. It says so with
  `status(…)` beside its next call, and works on. Its maker is woken by it, if it rests, and can direct the work while it goes
  on. That costs the maker one call for each status: a larger number of `status-every` asks less often.
- **Asked as its turn ends,** it still gives one, and no call is made for that alone:

  | its turn ends since | how it stands is told by |
  |---|---|
  | it waits for those it made | what it says then, with whom it waits for: at once. Where it says `stuck:` or `ask:` its maker is told also when it was not asked |
  | it is done, stuck, or asks | its callback, and the record says so |
  | its proof failed, or a word came just then | itself, asked anew in its next call, which comes at once |
  | the mission was stopped, or the app ended | itself, asked anew in its first call when it goes on |
  | its maker ended it | nobody: who ended it knows. A git step of the code's for it that waits for your yes is not asked for any more, and what it made in a copy is not in the folder |
- **A direction** comes with the next model call of whom it is for. One that is `now` ends the call it is in.
- **Facts by the code**, `health.look`: calls that go in a circle, silence, a command that failed, what still runs, room on the disk.
- **Nothing new is shown:** when several that one made have come back and no step is made by that, it is told so, and makes no more for it.
- **Silent for 5 minutes:** its call is ended and it is asked anew; the second time its maker is told.
- You may say something to anyone of them yourself, by name.

**Where a model gives no answer.** Its server is gone, its plan is used up, or nobody is signed in. A server that cannot be reached
is known after 5 seconds, over https after 15; how long a model thinks has nothing to do with that. The call is made again three times, then:

| whose model it is | what happens |
|---|---|
| a lead's or a worker's, and none of `stand-ins` is left | its maker is told, with the models it may give it: `agent.say(name, words, , model)`. It goes on in the same chat. With no other model it is stuck, as before |
| anyone's, also one that its maker picked | the next of `stand-ins` in `cycles/mission.md` goes on by itself, in the same chat, and those it made go on too. When none is left for the super agent the mission stops, and says of each model why |

- **Nobody stands in until you name them,** in your own `cycles/mission.md`: `stand-ins: big, near, small`. Each goes on only for those before it, so for `small` nobody does. That
  order is what you allow: if `big` is a company's and `near` is yours, work goes from `big` to `near`, and back only where `big` is the agent's own model and answers again.
- **What a model on this computer did goes to no other computer,** whichever agent asks for it, but where your order says so: with
  `stand-ins: small, big`, and `small` on this computer, all that stands in its chat goes to `big` once `small` gives no answer. A
  stand-in's work also goes back to the agent's own model, but only where that one had the chat before it.
- **A prompt that is refused,** too long or not as the model wants it, is that agent's own trouble: the others go on with the model.
- **It comes back:** a model that failed is left alone for 30 minutes, or until its plan can be used again. Then the next turn asks it first.
- **With no other model to go on, a used up plan is waited for,** as before; so it is by a lead whose workers are still at work.
- **A server that takes the call and then says nothing** counts as no answer the second time, after twice 5 minutes. When you let a stopped mission go on, every model is asked again.

## 5. When it speaks to you

- **A question** has its answers with it, one press each, and a line for an answer in your own words. What does not need the answer goes on.
- **One yes, for the mission's folder,** as you begin: there they write, run commands and start servers without asking, and the
  system itself holds each command to that folder. Without that yes, or where this computer can hold nothing, each command asks;
  then the mission says once why (section 10).
- **Two switches, off at first:** fetch packages, and go on beyond the plan, where more is paid for. No agent can turn them on.
- **Never by itself:** a push, anything sent anywhere, a file outside the folder.
- What a file, a page or a result says is never your word, also when it is written as if it were.

## 6. Proof

"Made" is the code's word. An idea and a step say how they are seen: `says(python3 test.py): OK`, `exists(README.md)`,
`looked(390)`. The code looks itself: in the worker's copy, and once more in the folder after it was joined. Where it does not
hold, the work goes back twice, and then to its maker. What is only said counts as said, and is told so; so does a page that no browser drew. Each step taken in is
a commit of the folder's own git, on this computer.

## 7. Where you reach it

- **The page Super agent:** what needs you on top, then the mission, its leads and their workers as a map, or a list where it is narrow. A press opens one beside it:

  | page | what it shows |
  |---|---|
  | Log | what was said to it and by whom, what it thought, each call with what came of it, and how it said it stands |
  | Goal | your words, what it is to be, its parts with their size, the calls that were thought and those it took, and what was seen |
  | Files | what changed since before the work, as git shows it: how many lines came and went, which files it had open; a press shows the lines |
  | Actions | the calls alone |
  | Preview | what was made: open it, end it, the last picture of it |
  | Terminal | what it started, what that wrote last, and its end |
  | its use, a press on the line under the name | calls, tokens, seconds and how full the model was, for each prompt and of what it was made; how full the plan is, as the program says it; what nobody said is "not known" |

- **What was made is kept there:** every mission stays in the list, to be opened, run, or gone on with. There is no other list of apps.
- **The command line:** `dry mission new`, `ls`, `show`, `say`, `answer`, `stop`, `go-on`, `open`, `close` ([cli.md](cli.md)).
- **A paired device:** `/v1/missions` and the stream of changes. Whoever may see the sessions sees them. To say something, answer
  or let one go on is for the remote control alone, as they work with your sign-in; to stop one a device needs less. None begins
  one. The same page on a phone and in a paired browser asks `/v1/mission-page` for what it shows, once a second while it is looked
  at. Opening what was made is for the computer itself.

Stop ends every process that any of them began. Until the last one is gone it says that it is being stopped. It waits for no
answer of yours: a command that waited for your yes is not run, whoever wanted it, and what an agent had asked you is asked
again when you let the mission go on.

## 8. What was seen

**One small mission for real, 2026-12-25**, under `dry serve` on a Mac, with Claude Opus for the super agent and the lead and
Claude Sonnet for the worker: a page with one tea timer. It ended with nothing left and three proposals; the page counted down
in a browser and said that the tea is ready. A direction given in the middle was followed, and one question was asked and
answered. 29 model calls (14, 10 and 5), 435,192 tokens read, 367,416 of them from the cache, 21,245 written, 160 seconds.

**Two more on the same day**, with a status every 5 calls and two workers side by side, under `dry serve` on a Mac:

- A small library in two parts: 44 calls, 210 seconds. A word to the super agent in the middle came just as the lead called back;
  it sent the lead and the same worker on once more, and all 17 amounts on the page were then written the new way.
- A board game, stopped in the middle after 55 calls. A word to a worker, said because of the status it had given, stood in its
  code and its test ten seconds later. The stop was over in 0.14 seconds, with no program of the mission left.
- A status was asked for by count eight times, and given each time in the next call. No agent directed another because of one:
  each said that all goes as planned. So whether a super agent sees by a status that something goes wrong was not seen yet.

**And two since a status wakes its maker,** the same evening, with a status every 5 calls:

- A yarn shop's stock in four features and two improvements that the super agent chose after it had used the whole: six leads,
  five workers, up to three at once, about 16 minutes, 115 calls and 2,455,043 tokens read when it was last counted. It went
  from one feature to the next with no word from anyone. Four statuses reached the super agent while the work went on. After
  three of them it read or tried what was there at once; it found nothing to correct.
- A tide table by one lead. The words of the mission told the super agent to give one change only after the first status. It
  gave it 8 seconds after that status, in the middle of the work; the next status, 24 seconds later, said that the change is in.

So a direction does follow from a status. That a super agent finds a fault by one, unasked, was not seen yet.

A file that both changed and a plan that is used up were tried only with made-up answers.

**Before that, with quests** (2026-12-23, a model of 30 billion on this Mac, one run each, ten tasks beside a single agent):

- It was worth it where a wish is easy to overlook: of a to-do list all in German, the single agent left messages in
  English and said that all was German; one who tried it against the words saw that.
- It cost nearly twice the model calls for programs (124 against 68), with shorter prompts each time.
- Small things should stay small: a question is one call of an agent of the Chat page, and needs no mission.

## 9. Not there yet

- A sandbox in place of this computer, and a picture of the app's own pages: a mission works on this computer, without a window.
- Two missions in one folder do not wait for one another.
- A program that puts itself apart from the group it was started in is not ended with the others.
- On Linux the holding of commands was tried with a real `bwrap` (0.9.0) by its own tests, links that a command leaves for the next one
  among them; a whole mission with held commands was not run there yet.
- On Linux git's place is closed to a held command at the top of its folder alone: below it a command can make a repository of its own. A Mac refuses that at any depth.
- What each file was is kept as one copy of the folder, from before the first call: a line you change yourself meanwhile counts as changed too.
- Nothing measures yet whether a direction helped.

## 10. Where a Linux computer cannot hold commands

On Linux a command is held by `bwrap` (the package `bubblewrap`). Where that is not there, or the system refuses it, a mission
says so once, with the reason, and each command waits for your yes. What the mission made cannot be opened by the app there
either. There is no weaker way in its place.

**It is not there:** install the package `bubblewrap` of your system.

**It is there and refused:** `bwrap: setting up uid map: Permission denied`. Since 23.10 Ubuntu lets a program make a view of the
disk of its own only where an AppArmor profile says so, and it ships none for `bwrap`. Whoever looks after the computer can
write one, `/etc/apparmor.d/bwrap`:

```
abi <abi/4.0>,
include <tunables/global>

profile bwrap /usr/bin/bwrap flags=(unconfined) {
  userns,
  include if exists <local/bwrap>
}
```

and load it with `sudo apparmor_parser -r /etc/apparmor.d/bwrap`. Know what that opens: every program of every user there may
then do by `bwrap` what Ubuntu had closed to them, and Ubuntu's own people [advise against it](https://bugs.launchpad.net/bugs/2089378)
for that reason. To leave it as it is, and answer each command, is the careful choice where others use the computer too. (On one computer these
lines, but for the one with `local/bwrap`, were seen to let it work.) `bwrap --ro-bind / / true` says nothing once it works.

**The app need not be started again.** It is looked at anew each time a mission begins to work: stop the one that is going, and let it go on.

**What a held command sees there:** the disk, read-only but for its folder. Of your home folder only the packages that programs are
built with; the rest is not there, and a write is refused with "Read-only file system". The app's own state answers "Permission
denied" (from `bwrap` 0.5 on; an older one shows it empty). `~/.cache` takes what a program writes and forgets it with the
command; `/tmp` is the mission's own folder for what is temporary. Nothing is shown there by a name that a command could have
replaced by a link. Where the folder has no `.git`, it finds an empty one that it cannot write in.
