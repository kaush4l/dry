# The command line: driving a running host from a terminal

Written with the code on 2026-12-17. Every command below was run, and the output under it is what it printed. The code is the truth: `crates/app/src/cli/` (one file per command or small group; `mod.rs` has the map).

`dry` with no command opens its window. `dry <command>` opens none: it asks the **host** of the state folder in the current directory (`./state`) to do something, and says what the host answered. The host is the one program that runs what the state says should run: the sessions' terminals, the instances' steps, the server. It is a `dry serve`, or the app's window.

```text
you, a script, another agent
      │  dry new shell · dry send shell-1 'make test' · dry wait shell-1 --text passed · dry read shell-1
      ▼
dry <command> ── reads state/host.json (port, pin of its key, token; mode 600)
      │           TLS to 127.0.0.1, the key checked against the pin, the token in a header
      ▼
the host (dry serve, or the window) ── its server: /v1/call, /v1/wait, /v1/sessions/…, /v1/events
      │
      ├── sessions: a shell, claude or codex in a terminal the host holds
      └── instances: agents with a run
```

No command reads or writes the state's files itself. A host does not notice what is written behind its back, and only a host has a screen to read.

## The commands

| command | what it does | asks the host | with `--json`, on stdout |
|---|---|---|---|
| `dry serve [--detached]` | be the host, with no window, until Ctrl-C or `dry quit` | (is one) | – |
| `dry quit` | ask the host to stop, with all it runs | `POST /v1/quit` | – |
| `dry new <kind> [--folder <path>]` | start a session: `shell`, `claude` or `codex`; prints its id | tool `start_session` | `{"done":"…","id":"shell-1"}` (`Opened`) |
| `dry new --engine <name> [--say <words>] [--folder <path>] [--mode <name>]` | start an instance: `helper`, `builder`, `designer` or `coder`, a program with its own tools (`--mode`: how it asks before it does something); prints its id | tools `start_instance`, `say_to_instance` | the same |
| `dry ls` | the sessions and the instances, one a line | `GET /v1/sessions`, `GET /v1/instances` | `{"sessions":[SessionCard],"kinds":[…],"instances":[Summary]}` |
| `dry send <id> <text> [--no-return]` | type the text and a Return into a session; say the words to an instance | `POST /v1/sessions/{id}/keys`; tool `say_to_instance` | `{"done":"Typed."}` (`Done`) |
| `dry key <id> <key>...` | press named keys in a session | `POST /v1/sessions/{id}/keys` | `{"done":"Typed."}` |
| `dry read <id> [--lines <n>]` | a session's screen as text; an instance's run, turn by turn | `GET /v1/sessions/{id}/screen`; `GET /v1/instances/{id}` | `ScreenText`: `{"id","columns","lines","text","ended","seq"}`; or `Shown`: `{"instance":{…},"run":{…}}` |
| `dry wait <id> (--text <text> \| --ended \| --reply \| --quiet <seconds>) [--seconds <n>]` | come back when it is so, or when the time is up (30 seconds when not given) | `POST /v1/wait`, 30 seconds at a time | `Waited`: `{"waited":"matched","text":"…"}`, `{"waited":"ended","ended":{"code":0}}`, `{"waited":"quiet"}`, `{"waited":"replied","text":"…"}`, `{"waited":"timed_out"}` |
| `dry stop <id>` | stop a session's program, or an instance's run | `POST /v1/sessions/{id}/stop`; tool `stop_instance` | `{"done":"shell-1: stopped"}` |
| `dry rm <id>` | remove a session | `POST /v1/sessions/{id}/remove` | `{"done":"shell-1: removed"}` |
| `dry follow <id>` | write what a session's program writes, as it comes | the stream `GET /v1/sessions/{id}/output` | a line per event: `{"event":"screen"\|"bytes"\|"ended","data":{…}}` |
| `dry events` | the host's changes, one JSON line each | the stream `GET /v1/events` | always: `{"event":"hello"\|"session"\|"session_gone"\|"instance"\|"growing"\|"gone","data":{…}}` |
| `dry pair [--close]` | open a pairing code for a new device, and show it | tool `pair_device`, then `GET /v1/pairing` | `{"code","address","check","link"}` (`OpenPairing`) |
| `dry pair --qr [--watch \| --control] [--address]` | the same, with the link as a QR picture; `--watch` or `--control` makes it the code of this machine's one remote control. Then waits until a device pairs (exit code 0) or the code is gone (2) | tool `pair_device` with `as`, then `GET /v1/pairing`, then `GET /v1/devices` twice a second | the same, and for a remote control's code `"grant"` and `"until"`; with `--json` nothing is waited for |
| `dry devices` | the paired devices; the remote control is marked, with what it may do | `GET /v1/devices` | `{"devices":[{"id","name","paired","seen"}]}`, the remote control also `"remote":true,"grant":"watch"` |
| `dry devices rm <id>` | remove a paired device | tool `forget_device` | `{"done":"d1: removed; it can no longer reach this server"}` |
| `dry web status` | which page this machine's server answers a phone's browser with (the app, built for a browser): its version and size, or why none. The folder `DRY_WEB` names, else `web/` beside the program (`scripts/page.sh` builds both from one code), else the fetched one | tool `web_client` when a host runs; with none, read here | `{"done":"…"}` |
| `dry web fetch` | fetch that page, and the Linux machine its agents run commands in, once from the app's published site into `state/web/`: `web.json` first, then every file, each kept only when its size and SHA-256 are the listed ones; put in place when all are in. Each step on stderr as it happens | nobody for the fetch (this program does it, and needs no host); then tool `web_client`, so a running host serves it at once | `{"done":"7.7 MiB in 3 files, checked: …"}` |
| `dry mission new <what you want>`, `ls`, `show`, `say`, `answer`, `stop`, `go-on`, `open`, `close` | what a super agent has made for you, feature by feature ([lifecycles.md](lifecycles.md), 14). `new` with `--folder <name>`, `--ask` (each command waits for your yes), `--fetch`, `--beyond`; `show <name> <agent>` is what was said in that chat; `open` says the address it is seen at, and `stop` comes back once all that ran has ended | tools `begin_mission`, `missions`, `say_to_mission`, `answer_mission`, `stop_mission`, `go_on_with_mission`, `run_made` | `{"done":"…"}` |
| `dry call <tool> ['<json>']` | any of the app's tools (`dry --tools` lists them) | `POST /v1/call` | `{"done":"…"}` |
| `dry help [<command>]` | the list, or one command's help; `--help` on any command is the same | – | – |

Ids are uniform: `shell-3` is a session, `helper-1` an instance. A command asks the host which of the two an id is.

Every JSON shape is the one the host's own server writes for that thing (`crates/core/src/remote/`, `crates/core/src/instances.rs`): a session in `dry ls --json` is the `SessionCard` a paired device is sent, and so on. The command line has no shapes of its own, but for `dry ls` (the server's two lists in one object) and the two streams (the server's event name and data in one object, on a line).

## What is printed where

- **stdout** is the result and nothing else: plain words, or with `--json` one JSON object on a line. `dry new shell` prints `shell-1`, alone, so `id=$(dry new shell)` works.
- **stderr** is everything about how it went: why it was refused, that a host was started, that there is nothing to list.
- **The host's token** is in the host's file and in a request header, and nowhere else: not in an output, not in a sentence, not with `--json`. Every test of the commands checks its output for it.

## Exit codes

| code | means |
|---|---|
| 0 | done |
| 1 | refused or failed, or called wrong: the sentence on stderr says why |
| 2 | timed out |
| 3 | no host runs the state here |

`dry wait` in full: 0 when what was waited for happened; 2 when the time ran out first; 1 when it never can (the program ended before the text showed, or the id is an instance's and a screen was waited for).

`dry serve` and `dry quit` follow the same table: `dry quit` with no host is 3, and one called with a word it does not take is 1.

The window's own flags (`--page`, `--check`, `--tools`, `--call`, `--copy-to`) are not commands and keep their own codes: a wrong one is 2, as it was.

## With no host

One rule, for every command:

- `new`, `send`, `key`, `wait`, `mission` and `call` **start a host in the background**, as `dry serve --detached` does, and say so in one line on stderr. They make or drive something, and that needs a host. (`mission ls`, `show`, `stop` and `close` do not: they are of the next kind.)
- Every other command **refuses**, with exit code 3 and the sentence that says what to run. A command that only looks, stops or removes has nothing to look at without a host, and starting one would start every session the state still asks for.
- `web` is the one command that needs none: `dry web fetch` does the fetch itself, and `dry web status` then says what a host started now would serve.

```text
$ dry ls
No host runs the state in state. Start one with `dry serve`, or in the background with `dry serve --detached`.
[exit 3]
$ dry new shell --json
dry: no host ran the state in state, so one was started in the background (process 98360, port 63133). `dry quit` stops it.
{"done":"shell-1: its terminal opens in the app's window, on the server page","id":"shell-1"}
[exit 0]
```

A host started this way outlives the terminal it was started from. Its log is `state/host.log`. `dry quit` stops it, and every session with it.

## One session, as it was typed

In an empty folder, with the login shell of the person who ran it (its prompt is theirs). `[exit n]` is the exit code, added after each command.

```text
$ dry serve --detached
dry serve: up on port 63079 (process 97293), in the background. Its log is state/host.log. `dry quit` stops it.
[exit 0]
$ dry new shell
shell-1
[exit 0]
$ dry send shell-1 'echo it-is-$((40+2))'
Typed.
[exit 0]
$ dry wait shell-1 --text it-is-42
shell-1 shows it-is-42.
[exit 0]
$ dry read shell-1 --lines 5
❯ echo it-is-$((40+2))
it-is-42

 ~                                               ✔  system    07:16:58 AM
[exit 0]
$ dry ls
shell-1  shell  running  /Users/sam
[exit 0]
$ dry send shell-1 'sleep 100'
Typed.
[exit 0]
$ dry key shell-1 ctrl-c
Typed.
[exit 0]
$ dry send shell-1 exit
Typed.
[exit 0]
$ dry wait shell-1 --ended
shell-1 ended: exit code 130.
[exit 0]
$ dry ls --json
{"sessions":[{"id":"shell-1","kind":"shell","mode":"native","state":{"ended":{"code":130}},"folder":"/Users/sam","title":"exit","columns":80,"lines":24,"version":11}],"kinds":["shell","claude","codex"],"instances":[]}
[exit 0]
$ dry rm shell-1
shell-1: removed
[exit 0]
$ dry quit
The host of the state in state stopped (process 97293).
[exit 0]
```

Two things to read in it:

- The text waited for is `it-is-42`, which the typed command does not contain (it says `$((40+2))`). A wait for a text sees the whole screen, the echo of what was typed too: wait for something only the answer has.
- `exit` after an interrupted `sleep` ends the shell with the sleep's code, 130. `dry send shell-1 'exit 0'` ends it with 0.

An instance needs a model. In a state with none, it is made and kept, and says what to put right:

```text
$ dry new --engine helper --json
{"done":"helper-1: kept, but it cannot start: No model to ask: add one on the page Models and use it, or make the file models/local.md in the state folder, such as\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1234/v1\n- model: the-models-name\nthen press Try again.","id":"helper-1"}
[exit 0]
$ dry ls
helper-1  helper  failed: No model to ask: add one on the page Models and use i…
[exit 0]
```

With a model, `dry new --engine helper --say 'list the files'`, then `dry wait helper-1 --reply --seconds 120` prints the model's answer, and `dry read helper-1` the run, turn by turn. (Not run for this page: it asks a model.)

The streams, each a line per event (cut here at the right):

```text
$ dry follow shell-1 --json
{"event":"screen","data":{"columns":80,"lines":24,"seq":3508,"repaint":"G2MbWzM4OzU7NzZt4p2vG1ttIBtbMzJtZWNobxtb…
{"event":"bytes","data":{"seq":3713,"bytes":"ZQhleGl0IDMICAgICAgbWzMybWUbWzMybXgbWzMybWkbWzMybXQbWzM5bRtbMkMb…
{"event":"ended","data":{"seq":3713}}
$ dry events
{"event":"hello","data":{"protocol":1,"name":"dry","may_start":false,"instances":[],"sessions":[{"id":"shell-1",…
{"event":"session","data":{"id":"shell-1","kind":"shell","mode":"native","state":{"ended":{"code":3}},"folder":"/Users/sam","title":"exit 3","columns":80,"lines":24,"version":7}}
{"event":"session_gone","data":{"id":"shell-1"}}
The host of the state in state stopped: there are no more events.
```

Without `--json`, `dry follow shell-1` writes the bytes themselves: first the ones that paint the screen as it is, then every byte the program writes. In a terminal of the session's size that is the program, live. It only reads: what is typed in that terminal does not reach the session.

## Keys

`dry key shell-1 ctrl-c enter` presses them in order. A key is one of: `enter`, `tab`, `esc`, `backspace`, `space`, `up`, `down`, `left`, `right`, `home`, `end`, `pageup`, `pagedown`, `insert`, `delete`, `f1` to `f12`, or one character; each with `ctrl-`, `alt-` or `shift-` before it (`ctrl-c`, `alt-f`, `shift-tab`, `ctrl-alt-left`).

The names and the bytes are in one place, `crates/core/src/terminal/keys.rs`: `named` reads a name as a `Key`, and `bytes` is the table the window's own keyboard uses.

`dry send` types a text as the keyboard would: its bytes, each line end as a Return, and a Return after it (`--no-return` leaves that off). After a lone `--` a text may start with dashes: `dry send shell-1 -- --version`.

## Pairing

`dry pair` does what "Pair a device" on the server page does, through the same tool: the server is switched on if it was off (it then listens for the home network, on the port the server page names), and a new code is opened, for 5 minutes, to be used once.

```text
Code:        ABC-234
Address:     192.168.1.20:8443
Check words: K7Q2-M9XA-3HRT-WE6P
Link:        https://192.168.1.20:8443/#pair=ABC234&pin=…
On the other device, open the link, or type the address and then the code. Pair only if it shows these same check words. The code works once, for 5 minutes.
```

(The values above are made up; the lines are the command's. It was not run for this page against a `dry serve`, which would have listened for the whole network. Its test runs it against a real host that listens on this machine alone, pairs a device with the code it printed, and lists that device with `dry devices`: `crates/app/src/cli/pair.rs`.)

The host makes the code and keeps it in memory. A program on the host's own machine that holds the host's token may read it (`GET /v1/pairing`), and nobody else: no paired device, no page.

### The remote control

`dry pair --qr --watch` (or `--control`) does what the two buttons of the pairing page's "Remote control" card do: the code it opens carries a grant, and the phone that trades it is this machine's one remote control. A phone let in to watch sees the instances and the sessions and changes nothing; the remote control types as you (a shell is as powerful as SSH). Such a device is asked of its grant alone, never of the switches for paired devices, and it takes the place of the remote control there was at the moment it pairs. An ordinary paired device is not replaced, and still follows the switches.

```text
(the QR picture: black on white in any terminal, with its light border)
Code:        ABC-234
Address:     Studio-Mac.local:8443
Check words: K7Q2-M9XA-3HRT-WE6P
Link:        https://Studio-Mac.local:8443/#pair=ABC234&pin=…
For:         this machine's remote control: it may watch, and changes nothing
Scan the picture with the phone's camera, or open the link on it. The code works once, for 5 minutes. The phone that pairs takes the place of the remote control there was, the moment it pairs.
The phone's browser will warn once that it does not know this Mac: go on, that first time. After that, a warning means stop.
Paired: d2  Sam's phone  paired 17 Dec, 21:04; last seen 17 Dec, 21:04  [remote control: it may watch, and changes nothing]
```

(Made-up values again, and for the same reason: its test runs it against a host that listens on this machine alone, reads the printed picture back into the link's squares, pairs a phone with it, then a second one in its place, and removes that one with `dry devices rm`.)

The link names the machine by its name on the home network (`/usr/sbin/scutil --get LocalHostName`, then `.local`), which stays the same when the router gives it another address; `--address` names the address instead, for a phone that does not find the name. On a computer that is no Mac the name is the one you give it in `DRY_NAME`, whole: `DRY_NAME=den.local dry serve …`, or its name on your own private network. Without it there is none, and a request that names one is refused (`host_refused`). A phone keeps the page on its home screen as an app, and takes notices for it, only where the certificate is one that browsers know. For that, have something in front that has one, and name it in `DRY_FRONT`: `tailscale serve --bg --https=443 https+insecure://127.0.0.1:8443`, and `DRY_FRONT=den.example.ts.net dry serve …`. What such a proxy passes on is never taken for this machine's own, whatever name it carries: it must be paired. The links then lead there (another dry is linked with `--control --address`, since the pin is of dry's own key). The code and the pin are after the `#`: a browser sends neither to a server. What a paired device may do is changed on this machine only, `dry call grant_device '{"id":"d2","grant":"control"}'`, and counts from that device's next request; `dry devices rm d2` cuts it off.

## What is not built, and what to know

- **`dry rm` of an instance**: the app has no tool that removes one. It is refused, in a sentence.
- **The server does not serve the app to a phone's browser yet.** A phone that scans the picture opens the link and is answered that there is no such route: the page that pairs and shows the sessions is the next step. The native client pairs with the same link.
- **The server's certificate does not name the `.local` name.** It was made once, with `localhost`, `127.0.0.1` and the address of that day; making it again would be a new warning in every browser that accepted it, so it is left as it is. The phone's browser warns once either way.
- **`dry follow` does not size the session** and does not catch Ctrl-C. In a terminal of another size a full-screen program looks wrong; after Ctrl-C in the middle of one, `reset` puts the terminal right.
- **`dry key` sends the bytes of a terminal that was asked for nothing.** A program that asked for application cursor keys (`vim`, `less`) is sent the plain arrows, which such programs take too, as a rule. The command line cannot see what the session's program asked for.
- **`dry wait --quiet` takes 25 seconds at most.** The host is asked 30 seconds at a time, and a quiet is counted within one asking.
- **A tool that switches the server on or off** (`dry call serve '{"on":"yes"}'`, and `dry pair` the first time) moves the host's server to another port while it answers, so the tool's own words are lost. The command finds the host again by its file and says so; `dry pair` then reads the code from there.
- **`dry --call` is not `dry call`.** The flag works on the files with no host, as it always did; beside a running host, the host does not notice what it wrote until something makes it look.
- **Not tried with the database store** (`state/state.redb`). The commands never open the store themselves, only the host does, so nothing here should differ; it was not run.

## Where the code is

| file in `crates/app/src/cli/` | what |
|---|---|
| `mod.rs` | the words told apart, the exit codes, where a command says things |
| `parse.rs` | words in, a `Command` out, or the sentence that says what is wrong: no host is asked |
| `help.rs` | `dry help`, and each command's own |
| `reach.rs` | finding the host; the one rule with none; a tool called through it |
| `new.rs` `ls.rs` `send.rs` `read.rs` `wait.rs` `stop.rs` `streams.rs` `pair.rs` `call.rs` | the commands |
| `qr.rs` | a link's QR picture as lines of half blocks, for `pair --qr` |
| `web.rs` | `web status` and `web fetch`: the page for phones (`crates/app/src/serve/web.rs` says where it is, `web_fetch.rs` fetches it, `crates/server/src/static_files.rs` answers it) |
| `serve.rs` `quit.rs` | the host itself |

Tests: the parsing in `parse.rs` (no host); each command against the program itself in a folder of its own, `crates/app/tests/cli.rs`; `pair` and a server-moving `call` against a real host inside the test, `pair.rs` and `call.rs`. The two routes only a local program may read (`/v1/pairing`, `/v1/devices`) are tested in `crates/server/src/calls.rs`.
