# Where work runs, and how the app hears and speaks

2026-12-23. The owner's request: a small set of dependencies; a native mode at full speed beside the sandbox; and
speech in and out, all behind abstracts whose implementations are picked while the app is built.

## 1. One rule for all of it

What differs between a computer, a phone and a browser is said in one file, `crates/app/src/host.rs`. The rest of
the app asks an abstract and never names a system. An implementation that the target cannot have is not compiled
in. One that is compiled in is asked at runtime whether it can work now (a permission, a missing device), and it
answers with a sentence.

```text
  built for            work runs in                 hears with                 speaks with
  a Mac                this computer · sandbox      Apple's Speech framework   AVSpeechSynthesizer
  Linux, Windows       this computer                none yet, says so          none yet, says so
  an iPhone            none (iOS starts no program) Apple's Speech framework   AVSpeechSynthesizer
  a browser            sandbox                      the browser's recogniser   speechSynthesis
```

## 2. Where work runs: `Place`

An agent's work is already plain data (`Work`: look, read, write, edit, run, start, stop, preview…), answered as
JSON. A place is whoever answers it. There are two.

| | This computer | Sandbox (unkernel) |
|---|---|---|
| speed | the machine's own | slower: a kernel compiled to wasm |
| programs | everything installed | Python and Bun; more by pip, bun |
| it can reach | whatever the person can | its own disk, the package indexes |
| guard | the person's yes | the sandbox itself |
| home folder | `~/dry`, or the one set in Settings | `/home/user` |

- `/home/user` stops being a constant: a place says its home, and prompts, tools and the page use that.
- An agent's file may say `place: computer` or `place: sandbox`; without it, the one in Settings counts. A name this
  build does not have is refused with a sentence, never silently changed to the other.
- On a Mac the default stays the sandbox. The person switches to the computer; no agent can.
- On the computer: the file tools stay inside the agent's folder, links included. A command starts there but has all
  of the person's rights, so it asks first: `every command` (default), `once a request`, or `never`.
- A command runs in the person's login shell, so its PATH is theirs. The model's key is never handed to it.
- Stop ends the command and what it started. A run that goes on (a server) is listed, stopped by its button, and
  ended when the app quits.

As built, 2026-12-23 (`crates/app/src/sessions/work.rs` has the trait, `crates/agent/src/computer/` does the work):

- `Place` is an abstract of the app, `sessions/work.rs`; `crates/chat` only knows the names of the two and the home of
  each (`machine.rs`). What the person chose for all is `agents-work.json`, kept by a tool that is theirs alone.
- A link inside an agent's folder is never followed, also one that points inside. That is what holds when a link is
  put in a folder's place while a file is written.
- Guards that a command could get round are not claimed to hold it: a yes is a yes to all it does. A program that
  leaves its process group (`setsid`) is not ended by Stop; if the app itself is killed, what an agent started goes on.
- No file tool writes a file called `HEAD`, or anything in a folder that has one: git takes such a folder for a
  repository and runs what its config names, also when a prompt only shows its state. A command has git told the same
  (`safe.bareRepository`).
- A page or a component that a model writes cannot change where agents work, by a button, a route, a form or a record
  that fills the place in. On the Settings page it may change what is around those rows, never the card they are in.
- What an agent started ends at quit also in a window that is not the host of its state folder.
- The look an agent gets at its server on this computer is the page's text: no picture, no pressing, and it is told so.
- Windows has no computer place yet; it says so. On Linux it is compiled, and nobody has tried it.
- An agent's `folder:` must be inside the home of its place. A whole path elsewhere is refused now, in both.

## 3. In and out: `Listener` and `Speaker`

```text
  Listener   can() ─► Ready | WillAsk(why) | NotHere(why)
             start(language) ─► events: Level(0..1) · Heard { words, is_final } · Ended(reason)
             stop()
  Speaker    can(), voices(), say(words, voice, speed), pause(), resume(), stop() ─► Began · At(word) · Ended
```

They carry no system's type, so the logic over them is plain code with tests, and a scripted listener drives it:

```text
  off ──press the microphone──► listening ──press again / Escape──► off
                                  │  level ─► the waveform          words stay in the box to be edited
                                  │  words ─► the box, after what was typed
                                  └─ every 8 s, and at the end ─► the model mends the settled sentences

  wake word on:  waiting ──"hey dry …"──► taking the command ──1.5 s of silence──► sent ─► waiting
                 (what is heard while waiting is kept 10 s in memory, never written, never sent to a model)
```

- **Mending** never touches words the person has edited, nor the sentence still being said. If the model is busy with
  a request, it is skipped. The box shows it was mended, and one undo takes it back.
- **Speaking** is off until switched on. It says the reply, not the steps, and no code. Its controls are in the box:
  stop, slower, faster, voice. Starting to dictate silences it, and it is not listened to while it speaks, so the app
  does not answer itself.
- **Always listening** is a switch, off by default, and a mark shows for as long as it is on.
- **Privacy, said on the page.** A Mac: recognised on the device; refused when the language cannot be. A browser: it
  is asked to recognise on the device; where it cannot, the page says that the sound goes to the browser's maker, and
  the person decides.
- Later, on the same two abstracts: duplex (`full-duplex.md`), camera and screen (`experiments/senses`).

## 4. Dependencies

Kept unless a crate's work is small and ours to do. Removed now: `portable-pty` (6 crates: it opens the computer's
own terminal and has nothing to do with unkernel) and `vte` (it cuts a program's output into letters and control
codes; the colours and the screen are ours already). Each is replaced by a small file of ours, tested against the
old one before the old one goes.

## 5. Environments: made when something needs one

2026-12-23, the second request. Most of what is asked of an agent needs no machine: an answer, a page of the app, a
file kept in its folder. So nothing starts until the first command, terminal or preview.

```text
  a request ─► does this step need to run something? ──no──► answered; no environment exists
                             │ yes
                             ▼
     the agent has one? ──yes──► that one
                             │ no
                             ▼
     which kind: the agent's file ─► Settings ─► what this build can have
           │ this computer (picked by the person, and possible here)      │ otherwise
           ▼                                                              ▼
     its folder on the computer                                   the sandbox is started
```

- One artifact with two calls: `env.list()` and `env.create(name, kind)`. The list says for each: name, kind, state,
  folder, what is installed, what runs, and which kinds this build can have and why not the others.
- `env.create` for the sandbox needs no yes. For the computer it asks the person, and only when Settings allow that
  kind: a model can ask for the computer, never take it.
- Nobody has to call it: the first command makes the default one. The tool is for a second environment, or to choose.
- A browser keeps one machine. There `env.create` gives that one back, with a sentence, and a folder of its own.
- Stopping and removing stay the person's, on the server page.

As built, 2026-12-23 ([env.rs](../crates/chat/src/env.rs), [environments.rs](../crates/app/src/sessions/work/environments.rs)):

- To write or change a file needs no machine: the text waits in the app's state (`agents-files.json`) and is written to
  the disk when the machine first runs. What was seen of a folder last is known while it sleeps.
- Two things of a file do start the machine: to open one that is only on the sandbox's disk, and the first write in a
  folder of an older state, whose files nobody has listed since.
- `env.create` also moves the agent there: its file names the place and folder from then on. The name `main` goes back
  to what its file said before. At most five for each agent.
- On a computer each further sandbox is a machine of its own. In a browser it is a folder in the one there is.
- Settings has a switch, *Agents may ask for this computer*, off until you set it. It counts as on where you chose this
  computer for all. Turned off, an agent works no more in a folder here that it made this way.
- The sandboxes of a deleted agent stay, with its files, until you remove them, and no other agent is put in one.
- A setting for all that names this computer gives way to the sandbox where there is none. An agent's own file never does.
- An agent whose file names a place that is not here can make no other: only the person changes that.

## 6. Permissions: one page in Settings

Every ability of the app is one row of one table, and the page is made from that table, so an ability cannot exist
without a row. A row says:

| | |
|---|---|
| what | microphone, speech to text, speaking, screen, notices, commands on the computer, files outside, network, being a server, what agents may call |
| state | ready · will ask · refused · not here, with the sentence why. Asked each time the page opens; asking shows no question |
| source | this device's system · the browser · a model (its name) · the sandbox |
| who gives it | the operating system, the browser, or this app |
| what can be done | give (makes the system ask), change here (every command, once, never), take back, or open the system's own settings |

- What only the system can take back is said so, with the way there; the app shows no switch that does nothing.
- The marks of `tools/may.rs` are shown here too: open to an agent, asks, the person's only. The person may make a mark
  stricter; loosening one is possible only for those marked as asking.
- No tool gives a permission. An agent may read this page (`permissions` in the list of what it can see), never press it.

As built, 2026-12-23 ([permissions.rs](../crates/app/src/permissions.rs) has the table, [host.rs](../crates/app/src/host.rs)
what each system tells): the page is Settings, Permissions.

- **The table:** 19 rows. A test fails when an ability of `targets.rs`, a permission of `host::Permission`, a place or a
  switch of yours (a tool named `allow_…`) has none, or when a row says "not here" of what `--check` finds.
- **Looked at again** every 2 seconds while the page is shown, since you may be in the system's settings. It asks nothing.
- **macOS:** a button opens the right pane of System Settings. Notices and hearing exist only in the app that
  `scripts/app.sh` builds. The system tells no app what you said about devices nearby, and the row says so.
- **A browser:** the microphone by `navigator.permissions`; where the browser does not tell, the row says that. The
  storage by `persisted`, with a button that asks to keep it. Taking back is said in words: a page cannot open those settings.
  The notices come from the computer the page is paired with, and are turned on and off here.
- **Not listed:** a camera, and the rest of the screen. The app uses neither.
- **A model as the source** has its place (`Source::Model`, by its name) and none uses it yet ([models.md](models.md)).
- **The marks:** *freely*, *asks*, *never*, for each tool an agent may call, kept as `marks` in the preferences only where
  yours is another than the app's. Everything that judges a model's call reads them: the call, the cards, a page or keys it
  writes, a button in a reply, the pages it reads, the chat's themes, and `dry mcp` (there only *never*, for the tools it
  shares). A line that cannot be read is never a way in: that tool is closed. While the preferences hold a section or a
  tool by a name there is not, every free tool asks, and a notice says which line it is.
- **Let run freely, still asked:** a program on this computer; an instance put to work in a folder of yours, or told
  something there, since its file tools ask nobody; and a page or keys file with a button for what asks, since the press on
  that button is not asked about again.
- **Moved here** from Settings: where agents work, and when a command asks. It is shown only where agents can work on this
  computer: elsewhere there is nothing to pick.
- **The network of a sandbox** has a row of its own, with the names of those you let reach the hosts on your list. It is
  switched by `allow_machine_network` on the command line: no page has a button for it yet.
- **Being a server** is ready only while it listens. Switched on and not started, or not able to, is said as not allowed,
  with why: the four states have no word for "it failed".
- **Notices on Windows** need the app to say who it is, which it does at the start. Not tried on Windows.
