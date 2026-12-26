# dry against Orca and T3 Code

Written 2026-12-16. What each app lets a person do, side by side, and the full list of what dry lacks.

## How this was gathered

| app | version read | source | not done |
|---|---|---|---|
| Orca | 1.4.311 (installed) | its CLI help, its bundled skill guides, the text and file names inside the app bundle, its public README | the app was never launched; behaviour is as declared, not as watched |
| T3 Code | 0.1.16 (2026-12-12) and the nightly of 2026-12-16 | its public repository: user docs, internals docs, the tool definitions, merged pull request titles | the app was never opened; some docs pages were not read in full |
| dry | working tree of 2026-12-16, nothing committed | the code itself, the plan's "Where it stands", the walkthrough | the desktop window was never looked at by eye |

Marks: **yes** = there, **part** = some of it, **no** = absent, **?** = could not be confirmed.

## The one difference under all the others

Orca and T3 Code do not run a model loop of their own. Both start other makers' coding agents (their command-line programs or kits) and are the workspace around them: worktrees, panes, review, phone, schedules.

dry is the loop itself: its own engine, its own four tools, any model address that speaks one of three APIs, sealed in one file that runs the same on a Mac and in a browser page.

So some rows below are not gaps to close but a different shape. Those are marked *different shape* in the list.

## Side by side

### Workspace and navigation

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| List of running work with status | yes (worktree cards, 9 agent states) | yes (Pinned / Active / Working / Snoozed / Settled) | part (instance cards with "doing"; no grouping or sorting) |
| Tabs, splits, pop-out windows | yes | yes (right panel tabs, pop-out in Labs) | no |
| Board view (kanban) | yes | no | no |
| Pin, archive, snooze, settle | part (pin, sleep) | yes | no |
| Unread and attention markers | yes | yes | part (dashboard "Waiting for you") |
| Onboarding / setup guide | yes | yes | no |
| Start work from an issue or pull request | yes | yes | no |
| Scratch work with no project | part (folder workspaces) | yes | yes (every instance has its own folder) |
| Pages, layout and components written in Markdown, changed while running | no | no | yes |

### Projects, repositories, git

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| Point an agent at an existing folder or repository | yes | yes | yes (a folder picked as the instance starts; the app's own state and git's own folder stay closed) |
| Git worktree per piece of work | yes | yes | no |
| Branch naming, base branch | yes | yes | no |
| Worktree cleanup rules | yes | yes | no |
| Several repositories in one project | yes | yes | no |
| Repository settings file | yes (`orca.yaml`) | yes (`t3.json`) | no |
| Disposable machine per workspace | yes | no | part (sealed instance: the loop is boxed, the terminal tool is not) |

### Agents and models

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| Runs other makers' agent programs | yes (20+) | yes (about 10, plus any ACP agent) | no (*different shape*) |
| Own model loop | no | no | yes |
| Any model address, three APIs, swap mid-run | no | part (switch provider mid-thread with a handoff) | yes (one saved run carried across all three) |
| Prompt and tool list as one editable file | no | no | yes (`engines/helper.md`) |
| Model, effort pickers per session | yes | yes | part (model changed at any time; no effort setting) |
| Several accounts per provider | yes | yes | not needed (*different shape*) |
| Fork a session from an earlier answer | yes | yes ("Edit from here") | no |
| Key entry in the app | yes | yes | no (name of an environment variable only, by choice) |

### Conversation

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| Words appear as the model writes | yes | yes | yes (window, browser, connected devices, terminal) |
| Stop a turn | yes | yes | yes (a running command or a model call) |
| Retry | yes | yes | yes |
| Queue a message behind the turn | yes | yes | part (held and sent after the reply; no edit or remove) |
| Steer the running turn | yes | yes | no |
| Attach files and pictures | yes | yes | no |
| Drafts kept | yes | yes | no |
| Yes/no before a risky step | yes | yes | yes (terminal tool) |
| Permission modes (ask / accept edits / auto / full) | yes | yes | part (ask each time, or `--yes` in the terminal program) |
| Plan mode | yes | yes | no |
| Slash commands, skills | yes | yes | no |
| Mention files, threads, pull requests in the message | yes | yes | no |
| Shorten a long run (compact), clear | yes | yes | part (shortens by itself when nearly full, or on a press; no clear: start a new instance) |
| Rewind with files restored (checkpoints) | ? | yes | no |
| Side question that leaves the main run untouched | no | yes (`/side`) | no |
| Goal the agent keeps working toward | no | yes (`/goal`) | no |
| Voice in, read aloud | part (voice in) | yes (both) | no |
| Find in conversation | yes | ? | no |

### Tools the agent holds

| tool | Orca | T3 Code | dry |
|---|---|---|---|
| Read, write, edit files | through the agent program | through the agent program | yes (own) |
| Terminal command | through the agent program | through the agent program | yes (own; desktop only) |
| Drive a browser | yes | yes | no |
| Drive desktop apps | yes | part (window snapshots) | no |
| Phone simulator | yes | yes | no |
| Outside tool servers (MCP) | yes | yes | no |
| Pull requests, CI logs, issues | yes | yes | no |
| Show a chart or page in the conversation | part (published pages) | yes | no |
| Ask the person for a secret safely | ? | yes | no |
| Search past sessions | yes | yes | no |
| Web fetch / search | through the agent program | through the agent program | no |

### Many agents

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| One agent messages another | yes (mail: question, handoff, status…) | yes (thread list / read / send / wait) | no |
| One agent starts another | yes | yes (`delegate_task`) | no (only an outside caller of the app's tools can) |
| Child cannot exceed parent's permissions | ? | yes | no |
| Planned runs with task graph and gates | yes | yes (Workflows, Labs) | no |
| Same prompt to several models at once | no | yes | no |
| Named standing assistants with memory | yes (Bots) | no | no |

### Schedules and triggers

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| Run on a schedule | yes | yes | no |
| Run on a signed web call | yes | yes | no |
| Run on repository events (CI failed, PR merged…) | yes | yes | no |
| Watch one pull request to the end | yes | yes | no |
| Pre-check that can skip a run | yes | part (filters) | no |
| Resume when a usage limit resets | ? | yes | no |

### Remote and phone

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| App is a server other devices join | yes | yes | yes |
| Headless server program | yes (`orca serve`) | yes (`t3 serve`, service install) | part (an example program, not a shipped one) |
| Pair by QR / one-time code | yes | yes | yes (code, QR, 16 check words) |
| Server key pinned by the client | part (end-to-end handshake, by name only) | ? | yes (attacked and shown) |
| Remove a device | yes | yes | yes |
| Phone: watch, type, stop, retry, say yes/no | yes | yes | yes (simulator only) |
| Switches for what a phone may do | ? | yes (scopes) | yes (starting, answering) |
| Reach from outside the home network | yes (relay, sign-in) | yes (T3 Connect, Tailscale) | no |
| Push notice when an agent needs you | yes | yes | yes (a paired page, at an address with a known certificate) |
| Phone app in a store, Android | yes | yes | no (iPhone simulator build only) |
| Browser as a client of a far server | yes | yes | no |
| Several machines, work placed across them | yes | yes | no |
| Share one conversation with a guest | no | yes | no |
| Run the agent itself inside a browser page | no | no | yes |

### Review

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| See what the agent changed (diff) | yes | yes | no |
| Line notes sent back to the agent | yes | yes | no |
| Stage, commit, push | yes | yes | no |
| Written commit / PR text | yes | yes | no |
| PR checks, comments, merge | yes | yes | no |
| File viewer and editor | yes | yes | no |

### Terminal and browser panes for the person

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| Interactive terminal pane | yes | yes | no |
| Sessions survive restart | yes | yes | n/a |
| Built-in browser pane | yes | yes | no |
| Pick a page element and send it to the agent | yes | yes | no |
| List of listening ports / dev servers | yes | yes | no |

### Finding and keys

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| Command palette | yes | yes | no (the element exists, no global one) |
| Search conversations | yes | yes | no |
| Shortcuts, rebindable | yes (~110) | yes | no (one: reload) |

### Looks and settings

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| Themes | yes | yes | yes (8 folders, variations, pictures, overrides) |
| Make and share a theme as a folder | part (plugin) | part (`t3 theme`) | yes |
| Pets / scenes | yes (one overlay) | no | yes (six, clock-driven scene) |
| Languages | yes | yes | no |
| Organisation policy | part | yes | no |

### Extending

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| Command line for the whole app | yes | yes | part (`--tools`, `--call`: 25 tools) |
| App's actions offered to outside agents as an MCP server | part (via CLI skill) | yes | no (same shape, no server) |
| Plugins | yes | part (custom front end) | no |
| New model API / tool / host by adding one type | n/a | part | yes (traits: Wire, Tool, Folder, Transport…) |

### Notices, history, use

| feature | Orca | T3 Code | dry |
|---|---|---|---|
| System notices, dock badge, sound | yes | yes | part (notices on a computer, from the built app; to a paired page, also closed; a count in a browser tab's title; no badge) |
| Token use and cost | part (use and limits) | yes (tokens, cost, 90 days) | part (tokens per instance; no cost) |
| Context-window meter | ? | yes | part (how full, in percent, when the model's file says what it `holds`) |
| Run kept and resumed after restart | yes | yes | yes |
| Store choice (files or database), move between | no | no | yes |

### Where it runs

| | Orca | T3 Code | dry |
|---|---|---|---|
| macOS | yes | yes | yes |
| Windows, Linux | yes | yes | not tried |
| Browser | part (phone web client) | yes (client only) | yes (client **and** agent host) |
| iPhone | yes | yes | simulator only |
| Android | yes | yes | no |

## The list of differences

Every item dry lacks, numbered. Size is a guess at the work: S = a day, M = some days, L = a week or more.
"Fits" says whether it sits inside dry's own rules (few tools, no brand names, any model, core tied to nothing).

### A. Blocks daily use: built on 2026-12-16

| # | what | where to read it |
|---|---|---|
| A1 | Model's words shown as they arrive | `crates/core/src/engine/wire/pieces.rs`, `crates/app/src/instances/growing.rs` |
| A2 | Cancel a model call in flight | `crates/agent/src/transport.rs` |
| A3 | Shorten a long run | `crates/core/src/engine/shorten.rs`, `engines/parts/` |
| A4 | Start an instance in an existing folder | `crates/app/src/instances/folders.rs`, `crates/agent/src/disk.rs` |
| A5 | See what the instance changed | `crates/core/src/engine/remembering.rs`, `crates/core/src/diff.rs`. Only what the file tools changed: a command run in the terminal is not recorded |
| A6 | Notice outside the window when an instance asks, fails or ends | `crates/app/src/alerts.rs`. On macOS from the built app only (`crates/app/mac/build-app.sh`) |
| A7 | Token use per run | `Used` in `crates/core/src/engine/run.rs` |
| A8 | Model changed after start | `change_model` in `crates/app/src/tools.rs` |

### B. Conversation

| # | missing | size | fits |
|---|---|---|---|
| B1 | Steer a running turn | M | yes |
| B2 | Edit or remove a held message | S | yes |
| B3 | Attach files and pictures | M | yes (pictures need the three wires to carry them) |
| B4 | Drafts kept | S | yes |
| B5 | Permission modes beyond ask-each-time | S | yes |
| B6 | Plan mode | M | yes (an engine file, not code) |
| B7 | Slash commands and skills | M | yes |
| B8 | Mentions of files and other instances | S | yes |
| B9 | Rewind to an earlier turn, files restored | L | yes (needs A5's record of changes) |
| B10 | Fork a run | S | yes (a run is plain JSON) |
| B11 | Side question | S | yes (a fork that is thrown away) |
| B12 | Standing goal | M | yes |
| B13 | Voice in, read aloud | M | later |
| B14 | Find in conversation | S | yes |

### C. Tools for the agent

| # | missing | size | fits |
|---|---|---|---|
| C1 | Outside tool servers (MCP client) | L | yes, and it is the way to keep the tool count low |
| C2 | Web fetch | S | yes |
| C3 | Drive a browser | L | through C1 |
| C4 | Drive desktop apps, phone simulator | L | through C1 |
| C5 | Pull requests, CI, issues | L | through C1 or the terminal |
| C6 | Show a page or chart in the conversation | M | yes (dry's own pages are already Markdown) |
| C7 | Ask the person for a secret | S | yes |
| C8 | Search past runs | M | yes |
| C9 | Terminal tool inside a browser page | L | open decision of yours |

### D. Many agents

| # | missing | size | fits |
|---|---|---|---|
| D1 | Instance reads and messages another instance | M | yes (the inbox idea already in your notes) |
| D2 | Instance starts a child instance, child bounded by parent | M | yes |
| D3 | Wake the caller when the child ends | S | with D1 |
| D4 | Planned run with a task graph and gates | L | later |
| D5 | Same prompt to several models | S | yes (dry's any-model shape makes this cheap) |
| D6 | Standing assistants with memory and outside chat apps | L | not now |

### E. Schedules and triggers

| # | missing | size | fits |
|---|---|---|---|
| E1 | Run on a schedule | M | yes |
| E2 | Run on a signed web call | M | yes (server exists) |
| E3 | Run on repository events; watch a pull request | L | after C5 |
| E4 | Pre-check that can skip a run | S | with E1 |
| E5 | Resume when a limit resets | S | yes |

### F. Remote and phone

| # | missing | size | fits |
|---|---|---|---|
| F1 | Real iPhone (signing, local-network prompt, resume after sleep) | M | yes; yours to sign |
| F2 | Android | L | later |
| F3 | Browser page as client of a far server | M | yes; named as not built |
| F4 | Reach from outside the home network | L | a relay is someone's service; a tunnel you own fits better |
| F5 | Push notices | done | `serve/push.rs`, `phone.js`: to the page of a paired device, by its browser's own push service |
| F6 | Shipped headless server program | S | yes (an example exists) |
| F7 | Per-address limit against a reconnect flood | S | yes; known open hole |
| F8 | Several machines, work placed across them | L | later |
| F9 | Guest link to one run | M | later |
| F10 | Phone sees the files an instance wrote | S | yes |

### G. Review and git

| # | missing | size | fits |
|---|---|---|---|
| G1 | Worktree per instance | M | yes |
| G2 | Line notes sent back to the instance | M | after A5 |
| G3 | Stage, commit, push from the app | M | yes |
| G4 | Pull request view, checks, merge | L | after C5 |
| G5 | File viewer / editor | L | viewer yes; editor not now |
| G6 | Worktree cleanup rules | S | after G1 |

### H. Panes for the person

| # | missing | size | fits |
|---|---|---|---|
| H1 | Interactive terminal pane | L | yes |
| H2 | Built-in browser pane | L | later |
| H3 | Tabs, splits, pop-out | L | yes |
| H4 | Command palette | S | yes (element exists) |
| H5 | Shortcuts for send, stop, switch | S | yes |
| H6 | Sort, group, pin, archive, snooze instances | M | yes |
| H7 | Board view | M | later |
| H8 | Onboarding | S | yes |

### I. Extending and the rest

| # | missing | size | fits |
|---|---|---|---|
| I1 | The app's 25 tools served as an MCP server | M | yes (already MCP-shaped) |
| I2 | More than one shipped engine file | S | yes |
| I3 | Plugins | L | not now; Markdown pages and themes cover much of it |
| I4 | Cost in money, context meter, use over time | M | after A7 |
| I5 | Export a run | S | yes |
| I6 | Languages | L | later |
| I7 | Windows, Linux builds tried | M | yes |

### Different shape, not gaps

- Catalogue of other makers' agent programs, their accounts and updates: dry is its own loop. The nearest fit is one engine file per job and one endpoint file per model.
- Key typed into the app: dry keeps only the name of an environment variable, by choice.
- Organisation policy, team sharing, sign-in relay: dry has no account.

## What dry has that neither has

1. Its own loop, small enough to read: `want` and `hear`, a run that is plain JSON.
2. Three model APIs behind one trait; one saved run carried across all three.
3. The agent sealed in one file with no imports; same file on the Mac and in a browser page.
4. The agent itself running in a browser page (files in the page's store), not only a client there.
5. Prompt, tool list and model named in one Markdown file per engine.
6. Pages, components, objects and themes as Markdown and TOML, changed while running, with confirm and discard.
7. Client pins the server's key, with check words; shown under attack.
8. Store as files or a database, moved either way with one command.

## Count

| group | items |
|---|---|
| A daily use | 8, all built 2026-12-16 |
| B conversation | 14 |
| C tools | 9 |
| D many agents | 6 |
| E schedules | 5 |
| F remote | 10 |
| G review | 6 |
| H panes | 8 |
| I rest | 7 |
| **all** | **73** |

Of 73: 27 are S, 27 are M, 19 are L. Open: 65 (22 S, 24 M, 19 L).

## Order I would build in

1. Group A, all eight: done.
2. C1 and I1 together: tool servers in and out. One piece of work closes C3, C4, C5 and gives every later feature a way in without a new built-in tool.
3. D1, D2, D3: instances that talk and start each other.
4. E1, E2: schedule and signed web call.
5. G1, G2, G3: worktree, notes, commit.
6. F1, F3, F7: real phone, browser client, flood limit.
7. The rest by need.
