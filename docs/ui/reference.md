# The UI reference

Written by `crates/core/build.rs` from `themes/default/theme.toml` and the
files in `ui/`, at every build. Edit those, not this.

The four layers, each using only the one above it:

| Layer | Where | Says |
|---|---|---|
| Root | `themes/`, `ui/layout.md` | values for the whole app: colours, sizes, type; the frame |
| Elements | `ui/elements/` | what exists, the keys it takes, its looks and sizes |
| Objects + components | `ui/objects/`, `ui/components/` | what is kept; how one record looks |
| Pages | `ui/pages/` | what goes in which region, in order |

## How a line reads

| Written | Means |
|---|---|
| `- button: Save` | an element, its first value given on its own line |
| `- button.quiet.small: Save` | the element, its look, its size (path = name) |
| indented `- call: save-data` | the element's other values, by name |
| indented `- label: Hi` under one that holds | what it holds: elements, or its parts |
| `- project-card: projects` | on a page: a component, once for each record of an object |
| indented `- empty: ...` under it | what shows when there are none |
| `{title}` | in a component: the record's value; left out when blank |
| `{id}` | in a component: the record's id, as words |
| `- form: projects` | on a page: fills in an object, a field for each value, and adds it |
| `- change: preferences.theme` | on a page: changes that one value at once, with no button |
| `- form` | in a component: the same, for the record shown |
| indented `- field: Title` | only these fields, in this order; the name is the value's |
| indented `- button: Add` | the words on the form's button (`Save` when left out) |
| `- call: remove` | in a component: the button removes the record shown |

A file never sets a colour, a size or a corner: those are the root's (tokens,
frame). A difference needs a name: a new look in the element's file, which
every page then has. Nor does it say what happens in a narrow window: the app
does that (see the frame).

## Root: tokens

In `themes/default/theme.toml`; every theme sets only what it changes. The
app applies them to everything at once (`bridge.rs`). The font family is a
preference (`set-preferences`, `font`), not a token: it is the person's.

| Token | For | Default (light) |
|---|---|---|
| `color-background-body` | Window behind everything | `#F1F4F7` |
| `color-background-surface` | Cards, panels and inputs | `#FFFFFF` |
| `color-background-muted` | Quiet fills: table headers, idle chips | `#E8ECF0` |
| `color-text-primary` | Body text | `#1D1D1F` |
| `color-text-secondary` | Hints and labels | `#6E6E73` |
| `color-text-disabled` | Disabled text | `#A4B0BC` |
| `color-text-accent` | Links and active navigation text | `#0066CC` |
| `color-accent` | Primary buttons and the focus ring | `#0A84FF` |
| `color-accent-hover` | Primary buttons under the pointer | `#0077ED` |
| `color-accent-muted` | Selection and active fills | `#0A84FF26` |
| `color-on-accent` | Text and icons on the accent | `#FFFFFF` |
| `color-border` | Hairlines between parts | `#0000001A` |
| `color-border-control` | Edges of inputs and controls | `#7D8894` |
| `color-overlay-hover` | Wash over anything under the pointer | `#0000000A` |
| `color-success` | Done, passed, saved | `#1E9E4A` |
| `color-warning` | Needs attention | `#C77700` |
| `color-error` | Failed or not allowed | `#E3193B` |
| `color-shadow` | Shadows under raised panes | `#0A1E3C14` |
| `color-glass` | Glass tint; its alpha is how clear the glass is | `#FFFFFF8C` |
| `color-glass-edge` | The rim of glass, where light catches it | `#FFFFFFB3` |
| `color-card` | A card on the work canvas: a lighter tint over its glass, with no blur of its own | `#FFFFFF66` |
| `color-highlight` | The bright line along a glass surface's top edge, where light catches it | `#FFFFFFF2` |
| `color-terminal-text` | A terminal's letters, where its program names no colour | `#1D1D1F` |
| `color-terminal-background` | A terminal's ground, where its program names no colour | `#FFFFFF` |
| `color-terminal-black` | A terminal's black (its colour 0) | `#1D1D1F` |
| `color-terminal-red` | A terminal's red (its colour 1) | `#C8102E` |
| `color-terminal-green` | A terminal's green (its colour 2) | `#1A7F37` |
| `color-terminal-yellow` | A terminal's yellow (its colour 3) | `#9A6700` |
| `color-terminal-blue` | A terminal's blue (its colour 4) | `#0969DA` |
| `color-terminal-magenta` | A terminal's magenta (its colour 5) | `#8250DF` |
| `color-terminal-cyan` | A terminal's cyan (its colour 6) | `#1B7C83` |
| `color-terminal-white` | A terminal's white (its colour 7) | `#6E7781` |
| `color-terminal-bright-black` | A terminal's bright black, a grey (its colour 8) | `#57606A` |
| `color-terminal-bright-red` | A terminal's bright red (its colour 9) | `#E3193B` |
| `color-terminal-bright-green` | A terminal's bright green (its colour 10) | `#1E9E4A` |
| `color-terminal-bright-yellow` | A terminal's bright yellow (its colour 11) | `#C77700` |
| `color-terminal-bright-blue` | A terminal's bright blue (its colour 12) | `#0A84FF` |
| `color-terminal-bright-magenta` | A terminal's bright magenta (its colour 13) | `#A475F9` |
| `color-terminal-bright-cyan` | A terminal's bright cyan (its colour 14) | `#3192AA` |
| `color-terminal-bright-white` | A terminal's bright white (its colour 15) | `#8C959F` |
| `space-margin` | Space around the work canvas, between it and the window's edge (px) | `12` |
| `space-inset-sm` | Padding inside a small surface (px) | `8` |
| `space-inset-md` | Padding inside a medium surface (px) | `12` |
| `space-inset-lg` | Padding inside a large surface (px) | `16` |
| `space-gap-sm` | Space between children of a small surface (px) | `4` |
| `space-gap-md` | Space between children of a medium surface (px) | `8` |
| `space-gap-lg` | Space between children of a large surface (px) | `12` |
| `radius-sm` | Corners of a small surface (px) | `6` |
| `radius-md` | Corners of a medium surface (px) | `12` |
| `radius-lg` | Corners of a large surface (px) | `18` |
| `font-size-body` | Size of all text the app writes, unless an element sizes it (px) | `16` |
| `font-size-code` | Size of code and other fixed-width text (px) | `13` |
| `glass-blur` | How soft glass is: the blur, in hundredths of the picture's width | `2.5` |
| `picture-background` | The picture behind everything: a picture's name, or none | `none` |

## Root: the frame (`ui/layout.md`)

One section per region. Rows say `height`; columns say `width`, and may say
`min`, `max` (px; left out, the width), `resizable` and `overlay` (`yes` or
`no`: floats over the content at its edge, instead of beside it); the
content may say `min`. Any region but the content may say `shows`: what of
the app's own it shows before what a page puts there (`pages`: the list of
pages, a click opens one; `running`: everything that runs, a line each as
`ui/components/running-line.md` lays one out, a click opens it; `palette`:
the button that opens the command palette; `themes`: a
dropdown of the themes; `variations`: the shown theme's variations, one
picked), or `nothing`.

A narrow window needs no rule of its own: the content keeps its `min`; the
right column narrows towards its `min`, then the left; still short, the right
folds into the content (after it), then the left (before it). Inside, each
element fills the width it is given, and a row wraps what does not fit. A
row's `height` is its least: when what it holds wraps, it grows.

| Region | Size | Min | Max | Resizable | Overlay | Shows |
|---|---|---|---|---|---|---|
| `header` | 44 | — | — | — | — | palette, themes, variations |
| `left` | 240 | 160 | 420 | yes | no | pages |
| `content` | the rest | 320 | — | — | — | — |
| `right` | 280 | 240 | 480 | yes | no | — |
| `footer` | 44 | — | — | — | — | — |

## Root: the keys (`ui/keys.md`)

A line binds a chord to one of the app's tools, written as a button's
`call:` is. `cmd` is the Command key on a Mac and reads as `ctrl` anywhere
else. A theme's `keys.md` is read over these, then the person's
`state/keys.md`: the last that binds a chord wins, and `nothing` takes one
away. While a terminal has the keyboard, only a chord written with `cmd`,
on a Mac, reaches the app; the rest is its program's.

| Chord | Calls | With |
|---|---|---|
| `cmd-k` | `open-palette` | — |
| `cmd-j` | `open-next-waiting` | — |
| `cmd-1` | `set-preferences` | page: dashboard |
| `cmd-2` | `set-preferences` | page: chat |
| `cmd-3` | `set-preferences` | page: agents |
| `cmd-4` | `set-preferences` | page: server |
| `cmd-5` | `set-preferences` | page: settings |
| `cmd-d` | `split-pane` | way: right |
| `cmd-shift-d` | `split-pane` | way: down |
| `cmd-shift-x` | `close-tab` | — |
| `cmd-rightbracket` | `show-tab` | to: next |
| `cmd-leftbracket` | `show-tab` | to: previous |
| `cmd-o` | `focus-pane` | to: next |
| `cmd-shift-o` | `focus-pane` | to: previous |
| `cmd-shift-m` | `move-tab` | to: next |
| `cmd-alt-up` | `resize-pane` | by: 5 |
| `cmd-alt-down` | `resize-pane` | by: -5 |
| `cmd-shift-enter` | `only-this-pane` | — |
| `cmd-shift-s` | `start-session` | kind: shell |
| `cmd-shift-e` | `start-instance` | engine: helper, open: home |

## Root: the words (`ui/words/`)

What the app's own code says, by name, a file for each language: English (`ui/words/en.md`), Español (`ui/words/es.md`).
Every file has every name, and the same `{places}` to fill in; the build
checks both. The preference `language` picks one. A page's words are in the
page's own file, and are not translated yet.

| Name | English |
|---|---|
| `chat.title` | Chat |
| `chat.here` | on this computer |
| `chat.in-browser` | in this browser |
| `chat.model-and-server` | Model and server |
| `chat.clear` | Clear |
| `chat.say` | Say something. Enter sends. |
| `chat.send` | Send |
| `chat.thinking` | thinking… |
| `chat.reading` | Reading {name}… |
| `chat.prompt-length` | Prompt length: {length} |
| `chat.prompts-sent` | Prompts sent for the last request: {count} |
| `chat.engine-stopped` | It stopped: {problem} |
| `chat.you-stopped` | You stopped it. |
| `chat.allow` | Allow |
| `chat.refuse` | Refuse |
| `chat.asks` | The model wants to use {tool}. Nothing is done before you say so. |
| `chat.pin` | Keep in view |
| `chat.unpin` | Put back |
| `chat.pinned` | {name} is kept in view above. |
| `chat.tab-prompt` | Prompt |
| `chat.tab-template` | Template |
| `chat.tab-system` | System prompt |
| `chat.tab-inference` | Inference |
| `chat.tab-tools` | Tools |
| `chat.about-prompt` | What the model is sent if you press Send now ({length}). It follows what you type. |
| `chat.about-template` | The prompt's shape: every section, and what goes in it. |
| `chat.about-system` | agents/{name}/agent.md, after its metadata. Sent as # Instructions. |
| `chat.about-response` | Response: responses/{name}.md, written as {format}. Sent as # Response Format. |
| `chat.about-inference` | Who answers, from the settings. The prompt's length is counted by the model's own tokenizer. |
| `chat.about-tools` | Sent as # Tools. Every agent has reply. |
| `chat.about-skills` | Skills, sent as # Skills; the model opens and closes them. |
| `chat.no-skills` | No skills for this agent. |
| `chat.skill-open` | (open) |
| `chat.measured` | prompt length |
| `chat.reasoning` | Reasoning |
| `chat.most-tokens` | Most tokens in an answer |
| `chat.not-a-number` | Most tokens in an answer: a whole number |
| `chat.context` | Context length: the prompt's length is measured against it. 64K when none is set. |
| `chat.back` | Back to the chat |
| `chat.stop` | Stop |
| `chat.stopping` | Stopping… |
| `chat.others-turn` | {name} is still working. It takes one request at a time. |
| `chat.tab-work` | Work |
| `chat.tab-design` | Design |
| `chat.phases` | Phases |
| `chat.phase-at` | {name}: {done} of {all} done |
| `chat.all-done` | Every phase is done |
| `chat.folder` | Its folder: {path} |
| `chat.folder-empty` | Nothing in it yet. |
| `chat.in-the-prompt` | open |
| `chat.about-open` | A file marked open is in every prompt. |
| `chat.getting-ready` | Getting its Linux machine ready… |
| `chat.tab-chat` | Chat |
| `chat.tab-preview` | Preview |
| `chat.tab-files` | Files |
| `chat.tab-terminal` | Terminal |
| `chat.tab-runs` | Running |
| `chat.open-files` | Open files |
| `chat.no-instance` | It has no instance yet. Say something, and one is started. |
| `chat.instance-stopped` | The instance does not run. |
| `chat.instance-start` | Start it |
| `chat.in-another-tab` | Another tab of this browser runs the instance, and only one tab can. |
| `chat.use-it-here` | Use it here |
| `chat.nothing-listens` | Nothing answers yet. Ask the agent to run its app, or start a server in the terminal: its page shows here. |
| `chat.no-answer-on` | Nothing answers on port {port} any more. |
| `chat.port` | Port {port} |
| `chat.reload` | Load again |
| `chat.phone` | Phone width |
| `chat.desktop` | Full width |
| `chat.errors` | {count} errors. The last: {error} |
| `chat.leave` | The app has a link to another site. It opens in a new tab, outside the preview: |
| `chat.leave-open` | Open this address |
| `chat.leave-not` | Do not open |
| `chat.preview-ready` | Something answers on port {port}. |
| `chat.preview-open` | Open the preview |
| `chat.download` | Download project |
| `chat.upload` | Upload files |
| `chat.uploaded` | Files put there: {count} |
| `chat.save` | Save |
| `chat.not-saved` | {path} has changes that are not saved. |
| `chat.close-anyway` | Close without saving |
| `chat.keep-editing` | Keep editing |
| `chat.changed-meanwhile` | {path} was changed since you opened it. |
| `chat.save-over` | Save mine over it |
| `chat.take-new` | Take the new one |
| `chat.no-runs` | Nothing goes on. What the agent starts and leaves running, such as a server, is listed here. |
| `chat.run-running` | running |
| `chat.run-suspended` | suspended |
| `chat.run-ended` | ended |
| `chat.suspend` | Suspend |
| `chat.resume` | Resume |
| `chat.new-terminal` | New terminal |
| `canvas.step` | Step {at} of {all}: {what} |
| `canvas.steps` | {all} steps. Go through them with the arrows. |
| `canvas.back` | The step before |
| `canvas.on` | The next step |
| `canvas.smaller` | Smaller |
| `canvas.larger` | Larger |
| `canvas.fit` | Fit |
| `canvas.nowhere` | {button} leads nowhere yet. |
| `canvas.note` | What should be different here? |
| `canvas.tell` | Tell the agent |
| `connect.title` | Connect a model |
| `connect.what-dry-is` | dry is a chat with an agent that writes files, runs small programs in a Linux machine of its own, and changes this app's pages when you ask. |
| `connect.about` | It needs a model to think with, and brings none: connect one you have, on a server you have a key for or on your own computer. |
| `connect.kind` | Kind of API |
| `connect.chat-api` | Chat completions |
| `connect.messages-api` | Messages |
| `connect.about-kind` | The server is asked at its address, then {path}. Nearly every server speaks chat completions; a few speak messages. |
| `connect.address` | Address |
| `connect.address-hint` | https://… or http://127.0.0.1:…, most end in /v1 |
| `connect.key` | Key, if the server asks for one |
| `connect.key-hint` | Leave empty for a server that needs none |
| `connect.key-is-set` | Set. Type another to replace it |
| `connect.not-a-key` | That is not a key: a key has no spaces or accented letters inside it. |
| `connect.key-in-page` | The key is held in this page's memory and sent to that server only. It is gone when you reload or close the page. It cannot be kept here: every page at {site} shares this browser's storage, and any of them could read it. |
| `connect.key-in-app` | The key is held in memory and sent to that server only. It is gone when the app is closed, unless you keep it. |
| `connect.keep-key` | Keep it in this computer's password store |
| `connect.key-not-kept` | The password store did not take the key. It is held until the app is closed. |
| `connect.key-again` | The key was not kept. Type it again to go on with {model}. |
| `connect.find` | Find its models |
| `connect.disconnect` | Disconnect |
| `connect.asking` | Asking the server for its models… |
| `connect.found` | Models there: {count}. Pick one to connect it. |
| `connect.pick` | Pick a model |
| `connect.filter` | Find by name |
| `connect.connected` | Connected to {model} at {server}. |
| `connect.privacy` | What you send, and what the agent reads to answer, goes to that server. Everything else stays with you. |
| `connect.before-here` | Your browser may ask whether this page may reach devices on your network: allow it. The server must also accept pages from {site}: that is its CORS setting. |
| `connect.never-from-here` | This browser lets no web page reach a model on your computer. Use a hosted server with a key, another browser such as Chrome or Firefox, or dry's Mac app. |
| `connect.not-an-address` | That is not an address: it begins with https:// or http://, and what follows a colon is a number. |
| `connect.key-needs-https` | Nothing was sent. {server} is plain http to another computer, where anyone on the way could read the key. Use its https:// address, or leave the key empty. |
| `connect.nothing-here` | Nothing answers at {server}. Start the model's server on this computer, and check the number after the colon. |
| `connect.nothing-there` | Nothing answers at {server}. Check the address and your connection. |
| `connect.not-allowed` | Your browser has not allowed this page to reach {server}. Open the site settings beside the page's address, allow local network access, then try again. |
| `connect.plain-from-https` | Your browser did not let this page reach {server}: it is plain http on another computer, and this page is https. Use an https:// address, or dry's Mac app. |
| `connect.closed-to-pages` | {server} is running, but does not accept this page. In the server's settings turn on CORS for {site}, restart it, then try again. |
| `connect.redirected` | {server} sends its visitors on to another address. That is not followed, so your key goes nowhere else. Type the address it leads to. |
| `connect.key-wanted` | {server} asks for a key. Type it above, then try again. |
| `connect.key-refused` | {server} did not accept the key. Check that it is whole, still valid, and for this server. |
| `connect.not-found` | {server} answers, but has no list of models there. Most addresses end in /v1. |
| `connect.refused` | {server} answered with an error ({status}). |
| `connect.not-an-answer` | Something answers at {server}, but not as a model's server does. Check the address, and the kind of API. |
| `connect.no-models` | {server} answers, and has no model. Load one there, then try again. |
| `connect.said` | It says: {words} |
| `connect.first` | Connect a model first: nothing was sent. |
| `connect.examples` | Something to begin with. A press puts it in the box below. |
| `connect.example-program` | Write a small Python program that prints the first 20 prime numbers, run it, and show me what it printed. |
| `connect.example-answer` | Compare three ways to make coffee in a table: how long each takes, what it needs, and how it tastes. |
| `connect.example-page` | Make a page in this app where I can keep a list of books to read. |
| `connect.without` | With no model there is still a Linux shell to try: open the Server page and press New instance. |
| `connect.answers` | How it answers |
| `connect.about-answers` | What is not set is not sent: many servers refuse what they do not know. |
| `connect.not-set` | not set |
| `connect.temperature` | Temperature, 0 to 2. Empty when not set |
| `agents.title` | Agents |
| `agents.new` | New agent |
| `agents.about-new` | An agent of its own: what it is told, what it may use, its chat and its memory. |
| `agents.new-name` | Its name: letters, digits, - and _ |
| `agents.new-about` | What it is for, in one line |
| `agents.make` | Make it |
| `agents.cancel` | Cancel |
| `agents.attention` | Needs attention |
| `agents.no-server` | No model server was reached |
| `agents.about-no-server` | Nothing answers at {server}, so no agent can think. Start it, or name another in the chat page's Model and server. |
| `agents.try-again` | Try again |
| `agents.unreadable` | Its file cannot be read |
| `agents.unknown-tools` | It names tools the app does not have |
| `agents.about-unknown-tools` | It cannot start with them: {names}. Turn them off under Tools. |
| `agents.who` | Who it is |
| `agents.name` | Name |
| `agents.about-name` | Its folder is named after it: agents/{name}/. A duplicate can have another name. |
| `agents.description` | Description |
| `agents.about-description` | What it is for, in one line. |
| `agents.instructions` | Instructions |
| `agents.about-instructions` | Every new chat starts from it. |
| `agents.how-it-thinks` | How it thinks |
| `agents.model` | Model |
| `agents.about-model` | The one it asks. |
| `agents.reasoning` | Reasoning |
| `agents.about-reasoning` | How hard it thinks before it answers. |
| `agents.the-apps` | The app's: {value} |
| `agents.memory` | Memory |
| `agents.about-memory` | It keeps what is worth knowing from one chat to the next. |
| `agents.note-work` | What it noted |
| `agents.about-note-work` | Facts, places, and what worked. |
| `agents.note-person` | What it knows of you |
| `agents.about-note-person` | What you like, and how you work. |
| `agents.note-empty` | Nothing yet |
| `agents.clear` | Clear |
| `agents.what-it-can-use` | What it can use |
| `agents.skills` | Skills |
| `agents.about-skills` | Know-how it opens when it needs it. |
| `agents.always` | Always at hand |
| `agents.about-always` | Skills that are in every prompt, whole. |
| `agents.artifacts` | Artifacts |
| `agents.about-artifacts` | Tools, skills and words that belong together, given at once. |
| `agents.from-artifact` | It has this from the artifact {name}. {about} |
| `agents.tools` | Tools |
| `agents.about-tools` | What it can do besides answer. Its reply is always there. |
| `agents.some-on` | {on} of {all} on |
| `agents.no-such-tool` | The app has no tool of this name. |
| `agents.how-it-works` | How it works |
| `agents.phases` | Phases |
| `agents.about-phases` | The parts of a longer piece of work, in order, each with a checklist. With none, it simply answers. |
| `agents.wait-for-me` | Wait for my yes |
| `agents.retries` | Second tries |
| `agents.about-retries` | How often it may answer again when an answer cannot be read. |
| `agents.folder` | Folder |
| `agents.about-folder` | Where its files and commands are, from the home folder of its Linux machine. |
| `agents.saved` | Kept |
| `agents.chat` | Chat with it |
| `agents.duplicate` | Duplicate |
| `agents.about-duplicate` | The same agent under another name, with an empty chat and an empty memory. |
| `agents.delete` | Delete |
| `agents.about-delete` | Delete {name}? It goes, with its chat and its memory, and so does every agent on its team. Its files stay in the Linux machine. This cannot be undone. |
| `agents.about-delete-shipped` | Delete {name}? It goes, with its chat, its memory and your changes, and so does every agent on its team. Its files stay in the Linux machine. This cannot be undone. It ships with the app, so it is there again as it was shipped. |
| `agents.keep` | Keep it |
| `agents.is-working` | It is working now. Stop it on the chat page first. |

## Elements (61)

Each is one file in `ui/elements/`, drawn by the library. The first value is
the words on the element's own line; the rest go inside it, by name. The
first look and size are the ones it has when none is asked for. Its measures
are the widths and heights it folds and grows by, so it fits a phone and a
wide window alike: `## measures` in its file, and a theme's `components.md`
may change one, `- grid.tile: 160`.

### accordion

Sections that open and close, one at a time.

Holds: `section` parts: its words, then elements inside

```markdown
- accordion
  - section: What is a theme?
    - label: A name, and the colors it sets.
  - section: What is a variation?
    - label: Light or dark.
```

### action-line

One thing to do, as a line in a list of them: its name, and at the line's other end a few quieter words saying what kind of thing it is, then the keys that do the same. With a `state`, a small mark before the name says how the thing stands, as a `status-line` has it (the same five words, the same colours and shapes). `picked` holds any words while it is the line the keyboard is on, which marks it as a picked page is marked. Pressed, with the pointer or the keyboard, it does one thing.

| Key | Takes |
|---|---|
| `name` | text (on its own line) |
| `about` | text, optional |
| `keys` | text, optional |
| `state` | text, optional |
| `picked` | text, optional |
| `call` | tool: the lines inside are what it is called with |

Holds: nothing

```markdown
- action-line: Home
  - about: page
  - keys: cmd-1
```

### agents

The agents there are (crates/chat), and all there is to say of one: a list of them with what each is for, and the open one's overview in sections of rows. A row has its name, a line that explains it and its value now; a press opens it in place to be changed, and a change is written to the agent's file at once (`agents/{name}/agent.md`, in the chat's own files: `state/chat/` on a computer, the page's storage in a browser). A change the file cannot take is refused, with its reason by the row. At its foot: chat with it, duplicate it, delete it. It takes the height its column has left, as the chat does. Where the list and the overview do not fit side by side, the list is a row of names above.

Measures (px): `least-height` 420, `list` 220, `overview` 340, `form` 720, `value` 260 · Holds: nothing

```markdown
- agents
```

### alert

Tells the person something they should know.

| Key | Takes |
|---|---|
| `text` | text (on its own line) |
| `title` | text, optional |

Looks: `info` (default), `success`, `warning`, `error` · Holds: nothing

```markdown
- alert: The theme is kept.
  - title: Saved
```

### avatar

Stands for a person, by the first letters of their name.

| Key | Takes |
|---|---|
| `name` | text (on its own line) |

Sizes: `medium` (default), `small`, `large` · Holds: nothing

```markdown
- avatar.small: Ada Lovelace
```

### badge

A count, on the corner of what it holds.

| Key | Takes |
|---|---|
| `count` | number (on its own line) |

Holds: any elements

```markdown
- badge: 3
  - avatar: Ada Lovelace
```

### breadcrumb

The way to the page shown, from the top. It takes nothing: where the page's file is says it. A press on a page above opens that page.

Holds: nothing

```markdown
- breadcrumb
```

### button

Does one thing when pressed. It calls one of the app's tools or, in a chat's reply, says something back: `say`, where `{volume}` is what the person set in the control labelled Volume; left out, its label and all that was set. Only a reply has someone to say it to, so a page's button has no `say`.

| Key | Takes |
|---|---|
| `label` | text (on its own line) |
| `call` | tool: the lines inside are what it is called with |
| `say` | text, optional |

Looks: `primary` (default), `quiet`, `danger` · Sizes: `medium` (default), `small` · Holds: nothing

```markdown
- button: Primary
```

### card

A box with a title, around things that belong together. Its first look, glass, is the theme's: a theme's `components.md` may pick another.

| Key | Takes |
|---|---|
| `title` | text, optional (on its own line) |

Looks: `glass` (default), `filled`, `outlined`, `plain` · Holds: any elements

```markdown
- card: button
  - row
    - button: Primary
    - button.quiet: Quiet
    - button.danger: Danger
    - button.small: Small
```

### change

Changes one value of an object at once, with no button: picked or typed as the object says. A refusal puts it back as it was. On a page the object has one record, the one it changes: `preferences.theme`. In a component it changes the record shown: `tokens.value`.

| Key | Takes |
|---|---|
| `value` | a value of an object with one record, `preferences.theme` (on its own line) |

Holds: nothing

```markdown
- change: preferences.variation
```

### changed-lines

What changed in a text, line by line: `+` before a line added, `-` before one removed, each in the theme's colour for it. The other lines are there to show where.

| Key | Takes |
|---|---|
| `lines` | text (on its own line) |

Holds: nothing

```markdown
- changed-lines: + One line added
```

### chat

A chat with one agent (crates/chat), picked in its strip: its messages, each step of its work a line, and the box that says the next thing, whose button stops it while it works. Beside them, its work when it has phases or a folder: each phase, the checklist of the one it is in, and the files there, the open ones marked. An agent with a folder has a project: its files, each opened in an editor by a press; a live preview of the app it runs, when something in its instance answers on a port; a terminal in its folder; and what goes on there, to be suspended or stopped. The tab Prompt has everything the model would be sent if it were sent now, following what is typed: the rendered prompt, its template, the system prompt and response, the inference, and the tools and skills. Until something is said, one sentence says what this is, with three requests to begin with; until a model is connected, the card that connects one is there too. A screen of its own has that card again, and how the model answers: how hard it reasons, and the context length the prompt is measured against (64K when none is set). On a computer its files are in `state/chat/`; in a browser, in the page's storage; the key is in neither. The model is the only thing it asks over the network, and nothing is asked before a press. It takes the height its column has left, as the workspace does. Where there is room for `project` across, the files are at the left, the terminal under the middle, and the messages at the right; with less, the messages have one pane beside them; and where not even two fit, everything is a tab, one at a time.

Measures (px): `least-height` 420, `talk` 280, `inspect` 320, `project` 940, `tree` 200, `project-talk` 300, `under-height` 220, `form` 640, `picture-height` 320, `mockup` 480, `pinned` 260 · Holds: nothing

```markdown
- chat
```

### checkbox

Ticked or not.

| Key | Takes |
|---|---|
| `label` | text (on its own line) |
| `on` | yes or no |

Holds: nothing

```markdown
- checkbox: Ticked
  - on: yes
```

### clipboard

Copies its words when pressed.

| Key | Takes |
|---|---|
| `text` | text (on its own line) |

Holds: nothing

```markdown
- clipboard: Copied from dry
```

### clock

The time, large, and the day under it. It keeps itself right.

Holds: nothing

```markdown
- clock
```

### collapsible

Words that show or hide what is under them.

| Key | Takes |
|---|---|
| `title` | text (on its own line) |
| `open` | yes or no |

Holds: any elements

```markdown
- collapsible: More about it
  - open: yes
  - label: It was hidden.
```

### color-picker

Picks a color. Its value is the one it begins with, `#112233`.

| Key | Takes |
|---|---|
| `label` | text, optional (on its own line) |
| `value` | text, optional |

Holds: nothing

```markdown
- color-picker: Accent
  - value: #D9733F
```

### columns

Columns inside a page's own column: a narrow one for what is read first beside a wide one for the rest. Each column's words say which it is: `narrow` takes about a quarter, `wide` what is left. Where the two do not fit side by side (a narrow window, a phone), each takes the whole width and they follow one another, in the order written: so a narrow column written first is on the left in a wide window and on top in a narrow one.

Measures (px): `narrow-column` 312, `wide-column` 380 · Holds: `column` parts: its words, then elements inside

```markdown
- columns
  - column: narrow
    - label.heading: Read first
    - label: A narrow column, beside the rest where there is room and above it where there is not.
  - column: wide
    - label.heading: The rest
    - label: The wide column takes the room that is left.
    - progress: 40
```

### command

A list to search, and pick from.

| Key | Takes |
|---|---|
| `hint` | text, optional (on its own line) |

Holds: `item` parts: its words, then a `call` inside

```markdown
- command: Find a command
  - item: Light
    - call: set-preferences
      - variation: light
  - item: Dark
    - call: set-preferences
      - variation: dark
```

### description-list

Names, each with what it stands for.

Holds: `entry` parts: its words, then elements inside

```markdown
- description-list
  - entry: Theme
    - label: Cat
  - entry: Variation
    - tag: dark
```

### dialog

A box over the page, open until it is closed. Its words open it, and head it when it has no title.

| Key | Takes |
|---|---|
| `text` | text (on its own line) |
| `title` | text, optional |

Holds: any elements

```markdown
- dialog: Dialog
  - title: A dialog
  - label: It stays until it is closed.
  - input: Type here
```

### empty

Says that there is nothing here yet, and what to do about it.

| Key | Takes |
|---|---|
| `title` | text (on its own line) |
| `about` | text, optional |

Holds: any elements

```markdown
- empty: No projects yet
  - about: A project you add shows here.
  - button: Add one
```

### folder-picker

A box for a folder's path, with a button that picks one from the system's own folders where there are any. Its hint shows while it is empty.

| Key | Takes |
|---|---|
| `hint` | text, optional (on its own line) |
| `value` | text, optional |

Holds: nothing

```markdown
- folder-picker: ~/notes
```

### form

Named fields, one under another. Given an object, it fills that in: a field for each of its values, typed or picked as the object says, then the button that keeps them. In a component it changes the record shown.

| Key | Takes |
|---|---|
| `object` | an object, optional: what it fills in (on its own line) |
| `button` | text, optional |

Holds: `field` parts: its words, then elements inside

```markdown
- form
  - field: Name
    - input: Your name
  - field: Variation
    - select
      - option: Light
      - option: Dark
```

### grid

Tiles side by side, all of one width, as many in a line as fit: more in a wide window, two on a phone, one in a narrow column. What does not fit goes on the next line, and the last line's tiles are no wider than the others. The gap between two tiles is the same across and down.

Measures (px): `tile` 148 · Holds: any elements

```markdown
- grid
  - tile: helper 1
    - about: Waiting for your yes or no to terminal
    - state: needs-you
  - tile: shell 2
    - about: Running
    - state: working
    - open: yes
  - tile: a builder the person gave a long name of their own
    - about: Done; say more to go on
    - state: waiting
  - tile: codex 4
    - about: Could not start: "/Users/ada/projects/site": there is no folder there.
    - state: failed
  - tile: claude 5
    - about: Ended with exit code 1
    - state: ended
  - tile: The Linux machine of shell 6
    - about: 412 MB in use, of at most 2048 MB
    - state: working
    - meter: 20
  - tile: local
    - about: A thing that does not run has no mark
  - tile.figure: 12
    - about: running
  - tile.figure: 2
    - about: need you
    - state: needs-you
```

### hover-card

More about some words, shown while the pointer rests on them.

| Key | Takes |
|---|---|
| `text` | text (on its own line) |

Holds: any elements

```markdown
- hover-card: Or on these words
  - label: More about them.
```

### image

A picture, by its https address, or drawn here as `data:image/svg+xml,<svg ...>`. The name of a picture a theme ships (`pebbles-light`) will do too, and any other `data:image/...` address, which carries the picture itself. What the app holds already is drawn at once. One on the web is not: asking for it tells its server that this page was read, and what the address says. So a small box names the server, with a button that loads it. Its `about` is said under it, and is what a screen reader reads.

| Key | Takes |
|---|---|
| `source` | text (on its own line) |
| `about` | text, optional |

Holds: nothing

```markdown
- image: pebbles-light
  - about: A picture the Cat theme ships
```

### input

A box to type one line in. Its hint shows while it is empty; its value is what is in it at first.

| Key | Takes |
|---|---|
| `hint` | text, optional (on its own line) |
| `value` | text, optional |

Holds: nothing

```markdown
- input: Your name
```

### kbd

A key, or keys pressed together: `cmd-k`.

| Key | Takes |
|---|---|
| `keys` | text (on its own line) |

Holds: nothing

```markdown
- kbd: cmd-k
```

### label

Words, with quieter words about them after. As a heading, it heads a group on a page; the page's own name is `page-title`. As a figure, it is a number to read from across the room. As code, it is text shown as it was written (a plan with its check boxes, a file): in the fixed-width font, so marks and indents line up, every line break kept, a line too long for its place wrapped, in a quiet box of its own; its quieter words go under the box.

| Key | Takes |
|---|---|
| `text` | text (on its own line) |
| `about` | text, optional |

Looks: `plain` (default), `heading`, `figure`, `code` · Holds: nothing

```markdown
- label: Every element, in every look and size
```

### link

Words that open a web page.

| Key | Takes |
|---|---|
| `text` | text (on its own line) |
| `address` | text |

Holds: nothing

```markdown
- link: The component library
  - address: https://github.com/longbridge/gpui-component
```

### menu

Choices that open under the words pressed.

| Key | Takes |
|---|---|
| `label` | text (on its own line) |

Holds: `item` parts: its words, then a `call` inside

```markdown
- menu: Menu
  - item: Light
    - call: set-preferences
      - variation: light
  - item: Dark
    - call: set-preferences
      - variation: dark
  - item: Does nothing
```

### notification

A note in the window's corner, there for a moment. Its words show it.

| Key | Takes |
|---|---|
| `label` | text (on its own line) |
| `message` | text |
| `title` | text, optional |

Looks: `info` (default), `success`, `warning`, `error` · Holds: nothing

```markdown
- notification: Info
  - message: The theme is kept.
  - title: Saved
```

### page-title

The name of the page shown, heading it. It takes nothing: the page's file says it, as it says the breadcrumb.

Holds: nothing

```markdown
- page-title
```

### pagination

Goes from page to page.

| Key | Takes |
|---|---|
| `pages` | number (on its own line) |

Holds: nothing

```markdown
- pagination: 9
```

### palette

The command palette, and the small button that opens it. The button shows its words, and beside them the keys that open the palette too, when a chord is bound to `open-palette` in `ui/keys.md`. Open, the palette is a box over the page, centred near the top: one box to type in, and under it a list of what the app can do with one press, a line each as `ui/components/palette-line.md` lays one out (the object `palette`). Typing filters the list, up and down move, Enter runs the line the keys are on, Escape or a press beside the box closes it, and a press on a line runs it. There is one palette, so every such button opens the same one. Its words are also what the empty box says.

| Key | Takes |
|---|---|
| `hint` | text, optional (on its own line) |

Holds: nothing

```markdown
- palette: Search and run
```

### popover

A small box that opens by the words pressed.

| Key | Takes |
|---|---|
| `text` | text (on its own line) |

Holds: any elements

```markdown
- popover: Popover
  - label: It opens by its button.
  - checkbox: It remembers
```

### progress

How far something has come, out of 100.

| Key | Takes |
|---|---|
| `percent` | number (on its own line) |

Holds: nothing

```markdown
- progress: 60
```

### qr

A square picture of a link that a phone's camera opens: dark squares on a light ground, with a light border so the camera finds its edge. Where the picture cannot be made, the link shows as words.

| Key | Takes |
|---|---|
| `link` | text (on its own line) |

Holds: nothing

```markdown
- qr: https://192.168.1.20:8443/#pair=ABC234
```

### radio

Picks one of a few, all in view. Its value is the one picked at first; left out, the first. Its label, when it has one, is over them.

| Key | Takes |
|---|---|
| `label` | text, optional (on its own line) |
| `value` | text, optional |

Holds: `option` parts: its words

```markdown
- radio: Size
  - option: Small
  - option: Medium
  - option: Large
```

### rating

Stars, out of five. Its label, when it has one, is over them.

| Key | Takes |
|---|---|
| `stars` | number (on its own line) |
| `label` | text, optional |

Holds: nothing

```markdown
- rating: 3
  - label: How it was
```

### row

Puts elements side by side.

Holds: any elements

```markdown
- row
  - button: Primary
  - button.quiet: Quiet
  - button.danger: Danger
  - button.small: Small
```

### select

Picks one of many, from a list that drops down. Its value is the one picked at first; left out, the first. Its label, when it has one, is over it.

| Key | Takes |
|---|---|
| `value` | text, optional (on its own line) |
| `label` | text, optional |

Holds: `option` parts: its words

```markdown
- select
  - option: Most recent
  - option: Position
```

### separator

A line between what is above and what is below.

Holds: nothing

```markdown
- separator
```

### setting

One thing a person may set: its name, a quieter line about it below, and the control for it on the other side.

| Key | Takes |
|---|---|
| `title` | text (on its own line) |
| `about` | text, optional |

Holds: any elements

```markdown
- setting: Preview tabs
  - about: One tab is used again until it is pinned.
  - switch
    - on: yes
```

### sheet

A panel from the window's side, open until it is closed. Its words open it, and head it when it has no title.

| Key | Takes |
|---|---|
| `text` | text (on its own line) |
| `title` | text, optional |

Holds: any elements

```markdown
- sheet: Sheet
  - title: A sheet
  - label: It comes from the side.
  - switch: It remembers
```

### shimmer

Words that shine while something is under way.

| Key | Takes |
|---|---|
| `text` | text (on its own line) |

Holds: nothing

```markdown
- shimmer: Reading the state...
```

### skeleton

Holds the place of words not here yet.

Holds: nothing

```markdown
- skeleton
```

### slider

Picks a number by dragging. Its label and the number are over it. It goes from 0 to 100 in steps of 1, when nothing else is said; `value` is where it begins, and left out, its least.

| Key | Takes |
|---|---|
| `label` | text (on its own line) |
| `min` | number, optional |
| `max` | number, optional |
| `step` | number, optional |
| `value` | number, optional |

Holds: nothing

```markdown
- slider: Volume
  - value: 40
```

### spinner

Turns while something is under way.

Sizes: `medium` (default), `small`, `large` · Holds: nothing

```markdown
- spinner.small
```

### status-line

One thing in a list of things that run: a small mark in the theme's colour for how it stands, its name, and under it a few quieter words, cut to one line where they are too long. Pressed, with the pointer or the keyboard, it does one thing: opens what it names. `state` is how it stands, one of five words: `needs-you` (the theme's warning colour, a full dot), `working` (the accent, a full dot), `waiting` (quiet, a ring), `failed` (the error colour, a full dot), `ended` (the quietest, a ring); any other word is drawn as `waiting`. `open` holds any words while it is the one shown, which marks the line as a picked page is marked, and nothing otherwise.

| Key | Takes |
|---|---|
| `name` | text (on its own line) |
| `about` | text, optional |
| `state` | text |
| `open` | text, optional |
| `call` | tool: the lines inside are what it is called with |

Holds: nothing

```markdown
- status-line: helper 1
  - about: Waiting for your yes or no to terminal
  - state: needs-you
```

### stepper

The steps of something, and the one it has come to: its value, or the first. Its label, when it has one, is over them.

| Key | Takes |
|---|---|
| `label` | text, optional (on its own line) |
| `value` | text, optional |

Holds: `step` parts: its words

```markdown
- stepper: How far it is
  - value: Set
  - step: Make
  - step: Set
  - step: Share
```

### switch

On or off.

| Key | Takes |
|---|---|
| `label` | text, optional (on its own line) |
| `on` | yes or no |

Holds: nothing

```markdown
- switch
  - on: yes
```

### tab

Several things in one place, one at a time.

Holds: `tab` parts: its words, then elements inside

```markdown
- tab
  - tab: Page
    - label: What the first tab shows.
  - tab: Themes
    - label: What the second tab shows.
```

### table

Things compared, with ` | ` between the columns and between a row's cells. Each row's cells are in the columns' order. Columns with no `|` between them are not columns but the table's title, over rows that need no names.

| Key | Takes |
|---|---|
| `columns` | text (on its own line) |

Holds: `row` parts: its words

```markdown
- table: Element | Holds | Remembers
  - row: slider | nothing | its number
  - row: card | elements | nothing
```

### tag

A short word that marks what something is.

| Key | Takes |
|---|---|
| `text` | text (on its own line) |

Looks: `primary` (default), `quiet`, `success`, `warning`, `danger` · Sizes: `medium` (default), `small` · Holds: nothing

```markdown
- tag: Primary
```

### terminal

A terminal's screen: what a program wrote, in letters of one width, with the cursor. Its id says which terminal; in a component that is a record's, `{id}`. Pressed, it takes the keyboard: what is typed or pasted goes to the program, and the wheel goes back through the lines that left the top. It is as wide as its place. Fixed, it is 24 lines high, wherever it is. As `fill`, it takes the height its column has left, down to the column's foot, less what comes after it there. It has a least height: two fifths of the window's, but never under 6 lines nor over 24. Where nothing is left for it, it is that high and its column scrolls: in a short window, in a narrow one (where one column holds the whole page), and inside a card, which has no height to give. While no terminal has that id, it says "No terminal is open here." When the program has ended, the screen stays as it was left and takes no typing. An id that is `sample`, or begins `sample-`, is a fixed screen with no program, for the gallery: each such id is a screen of its own.

| Key | Takes |
|---|---|
| `id` | text (on its own line) |

Looks: `fixed` (default), `fill` · Holds: nothing

```markdown
- terminal: sample
```

### tile

One thing as a tile, to be read at a glance among others of its size: a small mark for how it stands, its name under the mark, and under the name one line of quieter words, each cut to one line where it is too long. Pressed, with the pointer or the keyboard, it does one thing: opens what it names. `state` is how the thing stands, one of the five words a `status-line` takes, with the same mark: `needs-you`, `working` and `failed` (a full dot, and the tile is tinted with that state's colour, so one that is active reads apart from the rest), `waiting` (a ring), `ended` (a ring, and its words quieter). With no state there is no mark: the tile is a thing that does not run. `meter` holds a number from 0 to 100 while the thing has a measure (memory in use, of the most it may use), drawn as a small bar at the tile's foot. `open` holds any words while it is the one shown, which marks the tile as a picked page is marked. As a figure, its name is a number to read from across the room, with no mark: the words under it say what it counts.

| Key | Takes |
|---|---|
| `name` | text (on its own line) |
| `about` | text, optional |
| `state` | text, optional |
| `meter` | text, optional |
| `open` | text, optional |
| `call` | tool: the lines inside are what it is called with |

Looks: `thing` (default), `figure` · Holds: nothing

```markdown
- tile: helper 1
  - about: Waiting for your yes or no to terminal
  - state: needs-you
```

### tooltip

A hint about what it holds, shown while the pointer rests on it.

| Key | Takes |
|---|---|
| `text` | text (on its own line) |

Holds: any elements

```markdown
- tooltip: What the button does
  - button: Rest here
```

### wallpaper

The picture behind the app, to pick: those the app draws in the theme's own colours, one of the person's own, or none. A press shows it at once, in a theme of the person's own (`set_wallpaper`). On a computer a picture may also be dropped on it.

Measures (px): `choice` 104, `choice-height` 65 · Holds: nothing

```markdown
- wallpaper
```

### workspace

The panes of the workspace: the main area split into panes side by side and one above the other, each with a strip of tabs and, under it, what its shown tab shows: a session's terminal, as large as the pane (its program is told the letters that fit), an instance's run with the box that tells it more, an artifact's text, or a page. The pane with the focus has its strip and its edge in the accent; a press in a pane gives it the focus, and what is typed goes to its terminal. A divider between two panes is dragged to give one more room, and shows where the pointer is on it. Where the panes do not each have room for twenty letters by four lines, or the window is so narrow that its frame has folded a column into the content, the pane with the focus is shown alone, under a row of marks that switch panes; the layout stays as it is. It takes the height its column has left, as a terminal that fills does. It shows the layout the app keeps (`state/workspace.md`), which the workspace's tools change; `sample` in its place shows a fixed one with nothing behind it, for the gallery. A page shown in a pane does not show the workspace again.

| Key | Takes |
|---|---|
| `layout` | text, optional (on its own line) |

Holds: nothing

```markdown
- workspace: sample
```

## Objects

What is kept, one file each in `ui/objects/`, named as a page names it:
`## data`, each value with its kind: `text`, `text, optional`, `folder, optional`
(typed, or picked from the system's folders), `list` (commas between) or
`one of themes` (picked from another object's records, not typed). Inside a value, `- hint: ...` is what its box says while empty.
Every record also has an `id`.

`## source`, then `- app`, says the app fills it while it runs (`live.rs`);
`- app: one`, that it has one record, always there.
Left out, records ship from `ui/data/<object>/` and are kept as they are
added (`save-data`).

### app-tiles, from the app

The app itself, the dashboard's tiles: the theme it wears and in which variation, its font, the pet beside it, and what its state is kept in (a database, or files) with how much that is. A press opens the settings, or the state page for what is kept. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### app, from the app

The app itself, as it runs: the theme it shows, in which variation and font, the pet along the bottom, and how many projects it keeps.

| Value | Kind | Hint |
|---|---|---|
| `theme` | text | — |
| `variation` | text | — |
| `font` | text | — |
| `pet` | text | — |
| `projects` | text | — |

### artifacts, from the app

The artifacts the open instance keeps: texts it holds in front of itself, such as its plan. Its model is shown every one of them each time it is asked. `kind` is `text` for one kept as written, or what a live one shows (`clock`, `file`, `terminal`, `sessions`); `shows` is what the model is shown of it now.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `kind` | text, optional | — |
| `about` | text, optional | — |
| `shows` | text, optional | — |

### asked-model, from the app

The model the open instance asks, to pick another. There is none to pick for an instance on a far server, or while there is no model at all.

| Value | Kind | Hint |
|---|---|---|
| `model` | one of models | — |

### changed, from the app

The files the open instance changed with its own tools, against what they were before: the title says how much, the lines say what.

| Value | Kind | Hint |
|---|---|---|
| `title` | text | — |
| `lines` | text, optional | — |

### command-model, from the app

The box that keeps a program on this computer as a model: the name an instance asks it by, and the command, as typed in a terminal. The program is given the prompt on its input and its output is the answer.

| Value | Kind | Hint |
|---|---|---|
| `about` | text | — |
| `name` | text, optional | claude |
| `command` | text, optional | claude -p |

### connect, from the app

The two ways to connect to a server: the link its pairing card shows, or its address, which is looked at first. `title` says which server it is for.

| Value | Kind | Hint |
|---|---|---|
| `title` | text | — |
| `link` | text, optional | https://192.168.1.20:8443/#pair=… |
| `address` | text, optional | 192.168.1.20:8443 |

### connection, from the app

This app's connection to a server, while it has one: how the link stands, the last thing the server refused, and the words of the button that ends it.

| Value | Kind | Hint |
|---|---|---|
| `state` | text | — |
| `about` | text, optional | — |
| `disconnect` | text, optional | — |

### counts, from the app

How the things on the dashboard stand, counted, for the words beside each section's heading: `runs` ("1 needs you, 2 working"), `sessions` ("2 running, 1 ended"), `machines` ("2 in use"), `devices` ("On, 1 paired"), `models` ("2 kept"), `failures` ("1 to look at"). Each says "none" in its own words when there is nothing to count.

| Value | Kind | Hint |
|---|---|---|
| `runs` | text | — |
| `sessions` | text | — |
| `machines` | text | — |
| `devices` | text | — |
| `models` | text | — |
| `failures` | text | — |

### device-tiles, from the app

This app as a server, and the devices paired with it, the dashboard's tiles: first the server itself (whether it listens, and at which address), then each paired device with when it paired and was last seen. A press opens the pairing page, where each is changed. (The phone that steers this app as a remote control gets its tile here once the server says which device that is: `board.rs`, `devices`.) Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### devices, from the app

The devices paired with this app's server: each one's name, and when it paired and was last seen.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `paired` | text | — |

### ended-sessions, from the app

The terminal sessions whose program has ended, oldest first: those of `sessions` that could not start, ended by themselves, or were stopped, each with the same values.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `kind` | text | — |
| `runs` | text | — |
| `folder` | text | — |
| `about` | text | — |
| `state` | text | — |
| `mode` | text | — |
| `uses` | text, optional | — |
| `open` | text | — |
| `stop` | text, optional | — |

### engine-runs, from the app

The runs of the engine the home page shows, newest first: every instance of it, ended ones too, since the home page is where its work is looked back at. The one open on the page is marked. A press opens it there. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### engine-tiles, from the app

The engines there are, a tile each: its name, and what its file says it is for. The one the home page shows is marked as open. A press opens the home page showing that engine: on the dashboard it is the way to an engine's page, and on the home page the way to another engine. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### engines, from the app

The engines there are to start an instance of, from the files in `engines/`: each one's name, and what its file says it is for, in its first words. A record's id is the engine's name, as `start-instance` takes it. There is none where no instance may be started from here: on a phone that is connected to no server, or on a server that lets its clients steer and not start.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `about` | text | — |

### failure-tiles, from the app

What failed and still stands so: each instance whose last step went wrong, and each session that could not start, with the sentence that says why in a line. A press opens it, where the whole sentence is and it is tried again. With nothing failed there is none. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### far-server

The server this app is paired with, as it last answered about its sessions: one line saying how many it has, the kinds it opens, and what this device may do there (see them, type into them, open new ones), with how each switch that is off is switched on there. Or why it could not be asked: this app is paired with no server, or the server has seeing sessions switched off. The tool `far-sessions` asks the server again and keeps this line; nothing here is written by hand.

| Value | Kind | Hint |
|---|---|---|
| `state` | text | — |

### far-sessions

The sessions of the server this app is paired with, as that server listed them last: each by its id there (the record's id, `shell-1`), with its kind, how it stands and its folder's name in one line (`about`). They run on that server, not here. The tool `far-sessions` asks the server again and keeps the list; `attach-session` gives one of them a session here, which shows its terminal and types into it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `about` | text | — |

### found-models, from the app

The models the server looked at last said it has, one each, by the name the server knows it by.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |

### home-engine, from the app

The engine the home page shows: its name, and what its file says it is for. Which one it is, is a preference (`set-preferences` with `engine`), and it follows the run that is opened, so the page shows one engine and its runs together. With nothing picked it is the engine started when none is named.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `about` | text | — |

### instance, from the app

The instance open on its page, when one is: its name, what it is doing, where its files are, and the box for what to tell it next. `stop`, `retry` and `shorten` hold a button's words while that button can be used, and nothing otherwise, so the button shows only then. `phase` says where its run is in its engine's phases, and is there only for an engine that has phases.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `doing` | text | — |
| `phase` | text, optional | — |
| `folder` | text | — |
| `message` | text, optional | What it should do next |
| `asks` | text, optional | — |
| `used` | text, optional | — |
| `stop` | text, optional | — |
| `retry` | text, optional | — |
| `shorten` | text, optional | — |

### instances, from the app

The instances this app runs, oldest first: one agent each, with its own run and its own folder. Each says what it is doing now, and the last thing that happened in it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `doing` | text | — |
| `last` | text, optional | — |
| `folder` | text | — |

### kernels, from the app

The Linux machines the app runs now, one for each session in a machine of its own and, in a browser page, one for each instance that ran a command: whose each is (`belongs`), the memory in use inside it, with the most it can ever use (`memory`), what its disk keeps, which is there at its next start (`disk`; nothing for a machine with no disk), and what it may reach (`network`): "No network", which is how every machine starts, or that it may fetch from the hosts on the person's list, with what it fetched and each name it was refused, counted by the Mac app, which carries a machine's network. In a browser page a machine has no network. Asked of the page every few seconds while the server page is shown. Its id is its session's, or its instance's. There is none on a phone, nor for a program that runs on the machine itself.

| Value | Kind | Hint |
|---|---|---|
| `belongs` | text | — |
| `memory` | text | — |
| `disk` | text, optional | — |
| `network` | text | — |

### keys, from the app

The keys in force, a line each, in the order of the files they are read from: the app's own (`ui/keys.md`), then the shown theme's, then the person's (`state/keys.md`), the last that binds a chord winning. `chord` is the chord as a file writes it, `keys` the same as this machine's keyboard has it (`cmd` is `ctrl` off a Mac), `does` the tool it calls and what with, and `from` the file it comes from, in words. A chord bound to `nothing` is not in force, so it is not listed.

| Value | Kind | Hint |
|---|---|---|
| `chord` | text | — |
| `keys` | text | — |
| `does` | text | — |
| `from` | text | — |

### languages, from the app

Every language the app's own words are written in, a file each in `ui/words/`.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |

### looked, from the app

A server looked at by its address, before pairing: the words to compare with its own screen, and the box for its code.

| Value | Kind | Hint |
|---|---|---|
| `check` | text | — |
| `about` | text | — |
| `code` | text, optional | ABC-234 |

### machine-tiles, from the app

The Linux machines in use, the dashboard's tiles: whose each is (a session's, or an instance's), and the memory in use inside it against the most it may use, in words and as the tile's meter. A press opens the session or the run it belongs to. There is none where no Linux machine runs. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### model-address, from the app

The box that asks a server which models it has: its address, up to the version, and the name of the environment variable that holds its key when it wants one. `about` says what was looked at last.

| Value | Kind | Hint |
|---|---|---|
| `about` | text | — |
| `address` | text, optional | http://127.0.0.1:1234/v1 |
| `key` | text, optional | The variable that holds the key, such as OPENAI_API_KEY |

### model-tiles, from the app

The models kept to be asked, the dashboard's tiles: each endpoint file by its name, and the one a new run asks when nothing else is said marked as working. A press opens the models page, where one is added. With none kept there is none, and `model-warning` says what that means. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### model-warning, from the app

What is said while no model is kept: that nothing can run until one is, and where to add one. With a model kept there is none, so nothing shows.

| Value | Kind | Hint |
|---|---|---|
| `title` | text | — |
| `about` | text | — |

### model, from the app

A model the instances may ask, kept as an endpoint file: the name an instance asks it by, the address of a server that speaks the chat API, and the model's own name there. With `holds`, a run is shortened before it is too long for the model. `about` says where it is kept.

| Value | Kind | Hint |
|---|---|---|
| `about` | text | — |
| `name` | text, optional | local |
| `address` | text, optional | http://127.0.0.1:1234/v1 |
| `model` | text, optional | the-models-name |
| `holds` | text, optional | The most tokens it reads at once, such as 131072 |

### models, from the app

The models the instances may ask: the name of each endpoint file there is.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |

### new-instance, from the app

A new instance to start on this machine, and the folder it works in: one of the person's, or, left empty, a new one of its own. There is none where no folder can be chosen; `starting` says why.

| Value | Kind | Hint |
|---|---|---|
| `about` | text | — |
| `folder` | folder, optional | ~/notes |

### new-run, from the app

A new run of the engine the home page shows, started by its first words: one box and one button. `about` says what a press does, or, while no model is kept, what is missing and where to add one. What is typed goes to the tool `start-run`.

| Value | Kind | Hint |
|---|---|---|
| `about` | text | — |
| `words` | text, optional | What it should do |

### notices, from the app

What waits for the person: a change to a page not confirmed yet, or a file that could not be used, and why. With nothing wrong there are none.

| Value | Kind | Hint |
|---|---|---|
| `title` | text | — |
| `about` | text | — |

### pages, from the app

Every page a person is shown the way to, in the page list's order: the dashboard, home, the other pages the app ships, those saved while it runs, and settings last. Three are pinned (dashboard, home, settings): always there, under those names, in those places. The gallery is not among them: it is opened by its name alone (`dry --page gallery`, `?page=gallery` in a browser).

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |

### pairing, from the app

"Pair a device", while it is open on the server: the code to type, the link and its picture, and the words the other device must show. With no code open any more, only why, and `again` holds the words of the button that makes a new one.

| Value | Kind | Hint |
|---|---|---|
| `code` | text | — |
| `about` | text, optional | — |
| `link` | text, optional | — |
| `check` | text, optional | — |
| `again` | text, optional | — |

### palette, from the app

Everything the command palette lists, a line each, in the order it shows them while nothing is typed: every page a person is shown the way to; everything that runs (the object `running`, in its order), which a press opens; a line to go to the next thing that needs the person; what the workspace's panes can be told (split, close a tab, the next tab and pane, move a tab, more room and less, only this pane); every kind of session there is to start here, in each mode it can run in, and every engine; the shown theme's variations and every theme; what the open instance and the open session can be told with one press (stop, try again, shorten its run), while they can; and every binding of the keys file that is none of those. Built from what the other objects hold, so nothing is listed here that the app does not have. `name` is what the line says, `kind` a few words on what it is (`page`, `instance`, `session`, `workspace`, `start a session`, `theme`, `key`), `keys` the chord bound to the same call in the keys file, as this machine's keyboard has it, and `state` how a thing that runs stands (one of the five words of `running`). `tool` is the tool a press calls, as the app calls it, and `with` what it is called with, as JSON. No tool that needs words typed is listed: a palette that then asks for a name, a folder and a text is a form.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `kind` | text | — |
| `keys` | text, optional | — |
| `state` | text, optional | — |
| `tool` | text | — |
| `with` | text, optional | — |

### pane-empty, from the app

What a pane of the workspace says while it has no tab: `title` in a few words, `about` what to do about it, and `keys` the chord that opens the command palette, as this machine's keyboard has it (nothing when no chord is bound to it). Under it the pane offers the kinds of session there are to start (the object `session-kinds`).

| Value | Kind | Hint |
|---|---|---|
| `title` | text | — |
| `about` | text | — |
| `keys` | text, optional | — |

### pane-tabs, from the app

Every tab of the workspace's panes, in reading order: a pane's tabs first to last, pane after pane. Its id is what the tab shows, written as the tools take it: `session:shell-1`, `instance:helper-1`, `artifact:helper-1/plan`, `page:settings/keys`. `name` is what the strip says: the session's or the instance's name, the artifact's name with its instance's, the page's title. `kind` is one of `session`, `instance`, `artifact`, `page`, and `thing` the id of that thing alone. `pane` is the number of its pane, counted from 1. `state` is how a session or an instance stands, one of the five words of `running` (`needs-you`, `working`, `waiting`, `failed`, `ended`), so a tab has the mark its line in the list of what runs has; an artifact and a page have none. `shown` holds any words while it is the tab its pane shows, and `focused` while its pane is the one with the focus; each holds nothing otherwise.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `kind` | text | — |
| `thing` | text | — |
| `pane` | text | — |
| `state` | text, optional | — |
| `shown` | text, optional | — |
| `focused` | text, optional | — |

### panes, from the app

The panes of the workspace, in reading order: down the tree of splits, each split's parts first to last. Its id is its number, counted from 1, which is what `focus-pane` and `move-tab` take. `name` is that number, `tabs` how many tabs it has, and `shows` the name of the one it shows (nothing in an empty pane). `state` is how the thing it shows stands, one of the five words of `running`; `waiting` for an empty pane, an artifact or a page. `focused` holds any words while it is the pane with the focus, and nothing otherwise. There is always one pane at least.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `tabs` | text | — |
| `shows` | text, optional | — |
| `state` | text | — |
| `focused` | text, optional | — |

### pets, from the app

Every pet there is to pick: those the app ships, those saved, then none.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |

### preferences, from the app

What the person picked: the page shown, the pet and what it reacts to, the theme, the variation, the font and the language. There is one; a change shows at once, and at every start, but for the page: the app opens on the dashboard at every start.

| Value | Kind | Hint |
|---|---|---|
| `page` | one of pages | — |
| `pet` | one of pets | — |
| `reactions` | one of reactions | — |
| `theme` | one of themes | — |
| `variation` | one of variations | — |
| `font` | text | One installed here, or Amarante |
| `language` | one of languages | — |

### projects

Things built on purpose: what each is called, what it is, and what it is made with. Some ship with the app (`ui/data/projects/`); the rest are kept as they are added.

| Value | Kind | Hint |
|---|---|---|
| `title` | text | What it is called |
| `about` | text, optional | What it is |
| `uses` | list | Rust, GPUI |

### question, from the app

The tool call the open instance waits on the person's yes or no for, if one does: where it would run (`title`), the call whole (`asks`), the id of that call (`call`), which goes back with the answer, and the yes button's words (`yes`), which say where it runs. With nothing to answer there is none.

| Value | Kind | Hint |
|---|---|---|
| `title` | text | — |
| `asks` | text | — |
| `call` | text | — |
| `yes` | text | — |

### reactions, from the app

What a pet may react to, a record each: everything its file has a hook for, only what matters, or nothing.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `about` | text | — |

### remote-code, from the app

The code open for this Mac's remote control, while one is: `link` is what its QR picture holds, `code` the code to type instead, `waiting` until when it works and what the phone that scans it may do, `replaces` whom that phone replaces (when a phone is the remote control already), and `certificate` what the phone's browser will say the first time. `opened-as` is the grant the code carries (`watch` or `control`), and `by-address` the words of the button that opens a code whose link names the Mac's address instead, there while the link names the Mac by its name. None while no such code is open.

| Value | Kind | Hint |
|---|---|---|
| `link` | text | — |
| `code` | text | — |
| `waiting` | text | — |
| `replaces` | text, optional | — |
| `certificate` | text | — |
| `opened-as` | text | — |
| `by-address` | text, optional | — |

### remote-phone, from the app

The phone that is this Mac's remote control, when one is: its name, and what it may do (`may`). `to-watch` or `to-control` holds the words of the button that changes that, whichever it is not now. Its id is the paired device's (`d2`), which the buttons name. None while no phone is paired as the remote control.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `may` | text | — |
| `to-watch` | text, optional | — |
| `to-control` | text, optional | — |

### remote, from the app

This Mac's remote control, and how to make one: scan a QR picture with a phone, and that phone is let in. There is one at a time; a new phone takes the old one's place the moment it pairs. One record wherever this app can be a server. `watch` and `control` hold the words of the two buttons that open a code, and `watch-about` and `control-about` what each lets the phone do: all four are there while no code is open, and gone while one is (`remote-code` then shows it). `listens` says that the Mac listens on the home network, or that it will once a button is pressed. The phone that is the remote control now is `remote-phone`.

| Value | Kind | Hint |
|---|---|---|
| `about` | text | — |
| `watch-about` | text, optional | — |
| `control-about` | text, optional | — |
| `watch` | text, optional | — |
| `control` | text, optional | — |
| `listens` | text, optional | — |

### run-tiles, from the app

The engines' runs that have not ended, the dashboard's tiles: every instance that asks, works, waits for words or failed, the ones that need the person first; then, when some were stopped, one tile that counts them. A press opens the run on the home page, which then shows its engine. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### running, from the app

Everything that runs, in one list: each engine instance and each terminal session, the ones that need the person first. The window's frame shows it on every page (`running` in `ui/layout.md`), a line each (`ui/components/running-line.md`). Its id is the instance's or the session's. `what` is the engine's name or the session's kind; `where` says where it runs, in a few words ("On this computer", "In a Linux machine", "On another dry"). `state` is one of five words, the same for both kinds. `needs-you`: an instance waits for the person's yes or no to a call; a session's program rang the terminal's bell since the person last looked at its terminal or typed into it. `working`: an instance's model is asked or a tool of its runs; a session's program runs, or is being started. `waiting`: an instance is done with its turn and waits for words. `failed`: an instance's last step failed; a session could not start. `ended`: an instance was stopped; a session's program ended. The bell is the only sign a terminal session gives that it needs the person: a program in a terminal says nothing else the app can read. One that waits without ringing shows as `working`, and one that rings for another reason shows as `needs-you` until its terminal is looked at. They come in this order: `needs-you`, `working`, `waiting`, `failed`, `ended`; within one state, the one that changed last first where the app knows (an instance's count of changes), then by number. `doing` is what it is doing or wants now, in a few words. `open` holds the name of its page (`instance`, `server`) while it is the one that page has open, and nothing otherwise: the frame marks its line while that page is the one shown. No time is kept of either kind, so none is shown.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `what` | text | — |
| `where` | text | — |
| `state` | text | — |
| `doing` | text | — |
| `open` | text, optional | — |

### server, from the app

This app as a server, so devices on the home network can see and steer its instances: whether it is on, where it is reached, and, while it is on, whether those devices may start instances too (`starting`) and answer an instance's questions (`answering`), and what they may do with the sessions here: see them (`seeing`), type into them (`typing`: a shell on this machine, as the person) and open them (`opening`). `start`, `stop`, `pair`, `allow`, `forbid` and each name ending in `-yes` or `-no` hold a button's words while that button can be used, and nothing otherwise, so the button shows only then.

| Value | Kind | Hint |
|---|---|---|
| `state` | text | — |
| `start` | text, optional | — |
| `stop` | text, optional | — |
| `pair` | text, optional | — |
| `starting` | text, optional | — |
| `allow` | text, optional | — |
| `forbid` | text, optional | — |
| `answering` | text, optional | — |
| `answer-yes` | text, optional | — |
| `answer-no` | text, optional | — |
| `seeing` | text, optional | — |
| `see-yes` | text, optional | — |
| `see-no` | text, optional | — |
| `typing` | text, optional | — |
| `type-yes` | text, optional | — |
| `type-no` | text, optional | — |
| `opening` | text, optional | — |
| `open-yes` | text, optional | — |
| `open-no` | text, optional | — |

### session-kinds, from the app

The kinds of session there are to start here, from the files in `sessions/`: each one's name, what it is, and what it runs. On a computer all of them; in a browser page the shell alone, since its Linux machine has no other program yet and reaches no network. A shell in a Linux machine of the app's own is called an `instance`: the one kind there in a page, and the first on a Mac. `kind` and `mode` are what the button starts: the kind's name, and `native` or `embedded`. There is none where no terminal can be started (a phone).

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `kind` | text | — |
| `mode` | text | — |
| `about` | text | — |
| `runs` | text | — |

### session-place, from the app

Where a session started here runs, in one sentence: on this computer, as the person; or, in a browser page, in a Linux machine of its own inside the page, which reaches nothing outside itself. On a phone, why none can be started.

| Value | Kind | Hint |
|---|---|---|
| `here` | text | — |

### session-tiles, from the app

The terminal sessions that have not ended, the dashboard's tiles: each with what it runs and where (on this computer, in a Linux machine, on another dry); then, when some ended, one tile that counts them and opens the server page, where each is started again or taken away. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### session, from the app

The session open on the server page, when one is: its name, what it runs, where (`about` says both in one line), and how it stands. Its id is its terminal's. `stop` holds a button's words while its program runs, and nothing otherwise, so the button shows only then.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `runs` | text | — |
| `folder` | text | — |
| `about` | text | — |
| `state` | text | — |
| `stop` | text, optional | — |

### sessions, from the app

The terminal sessions this app keeps, oldest first: each a program in a terminal, in a folder. On a computer the program is the person's own (the login shell, `claude`, `codex`); in a browser page it is the shell of a Linux machine of the session's own, inside the page. Each says what it runs, where (`about` says both in one line), and how it stands. `mode` says where its program runs, in a few words ("On this computer", "In this page"); `uses` holds what its Linux machine uses while it runs in a page, and nothing otherwise. `open` holds the words of the button that opens it ("Start again" once its program has ended, since opening it then starts it again); `stop` holds a button's words while its program runs, and nothing otherwise, so the button shows only then.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `kind` | text | — |
| `runs` | text | — |
| `folder` | text | — |
| `about` | text | — |
| `state` | text | — |
| `mode` | text | — |
| `uses` | text, optional | — |
| `open` | text | — |
| `stop` | text, optional | — |

### starting, from the app

Where the instances shown run, and whether a new one may be started from here: `here` says where they run; `new` holds the button's words while one may be started with no folder to choose, and `no-folder` says why there is none (with one to choose, `new-instance` asks for it); `hint`, while none is shown, what to do about it. Connected to a server that does not allow it, none may be started; removed by the server, nothing is hinted.

| Value | Kind | Hint |
|---|---|---|
| `new` | text, optional | — |
| `no-folder` | text, optional | — |
| `here` | text | — |
| `hint` | text, optional | — |

### state, from the app

Everything the app keeps, one line each: every document and every file, by the name it is kept under, in a folder of files or in the database alike.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `kind` | text | — |
| `size` | text | — |

### status, from the app

What the app keeps, counted: one line for each kind of thing.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `count` | text | — |
| `about` | text | — |

### summary, from the app

The dashboard's summary, three figures to read from across the room: how many things need the person, how many run, and the memory the Linux machines use of the most they may (with none in use, how many there are: none). `name` is the figure, `says` what it counts. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### themes, from the app

Every theme the app can show: those it ships, then those saved. A new one starts as the default theme.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | Its name |

### tokens, from the app

Every value the app is drawn with, as shown now: a colour, a size or a picture, and the layer it comes from. A value is read through three layers, the last that sets it winning: built in, then the picked theme, then yours. A change here is yours: it is kept in the preferences, on top of whichever theme is picked. Left empty, yours is taken away.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `about` | text | — |
| `value` | text, optional | — |
| `from` | text | — |

### turns, from the app

What happened in the open instance's run, oldest first: what the person said, what the model said, and each tool it ran with what came back.

| Value | Kind | Hint |
|---|---|---|
| `who` | text | — |
| `said` | text, optional | — |
| `back` | text, optional | — |

### variations, from the app

The variations the shown theme has: light and dark, then any of its own.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |

### waiting, from the app

What waits for the person now, the dashboard's first look: each instance that asks for a yes or no, with its question in a line, and each session whose program rang the bell. In the order the list of what runs has them. With nothing waiting there is none. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

## Components

How one record looks, one file each in `ui/components/`: only `## layout`,
with the record's values in braces. What it shows is the page's to say, so a
component works for every object that has the values it names.

| Component | Is |
|---|---|
| `app-card` | The app as it runs: its look, and how much it keeps. It changes when the app does. |
| `artifact-card` | One artifact of an instance: its name, its kind, what that kind means, and what the model is shown of it now, as it was written: a plan's check boxes and indents line up. |
| `changed-file` | One file an instance changed: how much, and the lines. |
| `command-model-form` | Keeps a program on this computer as a model to ask. |
| `connect-card` | The two ways to connect to a server, each a box of its own: the link its pairing card shows, or its address, to see its check words first. |
| `connection-card` | This app's connection to a server: how it stands, what the server refused last, and the button that ends it. |
| `device-line` | One paired device: its name, when it paired and was last seen, and the button that removes it, behind a dialog that asks first. |
| `devices-heading` | The heading over the dashboard's section "Server and devices", with how its things stand counted on the same line. |
| `engine-heading` | The engine the home page shows: its name, and what it is for. |
| `engine-start` | One engine to start an instance of: a small button with its name. Resting the pointer on it says what the engine is for. The new instance works in a new folder of its own, and waits among the instances for its first words. |
| `failures-heading` | The heading over the dashboard's section "Recent failures", with how its things stand counted on the same line. |
| `far-server-card` | The server this app is paired with, as it last answered about its sessions: how many it has, and what this device may do there, or why it could not be asked. |
| `far-session` | One session that runs on the server this app is paired with, and the button that attaches to it: it then shows among this app's own sessions, and is typed into from here, as by a remote control. |
| `found-model` | One model a server has, and the button that keeps it to be asked. |
| `instance-card` | One instance: its name, what it is doing now, and the last thing that happened in it. |
| `instance-panel` | The instance open on its page: what it is doing, the phase of its work when its engine has phases, where its files are, a box for what to tell it next, and the buttons that stop it or try again. |
| `kept-model` | One model kept to be asked, by the name an instance asks it by. |
| `kernel-line` | One Linux machine a browser page runs: whose it is, the memory it uses, and the button that stops it. Stopping a session's stops the session; an instance's is made again by its next command. |
| `key-line` | One key in force: what it does, the chord as the keys file writes it and the file it comes from, and at the other end the keys as this machine's keyboard has them. |
| `looked-card` | A server looked at by its address: its check words, and the box for its code, to give only when its own screen shows the same words. |
| `machines-heading` | The heading over the dashboard's section "Linux machines", with how its things stand counted on the same line. |
| `model-address-form` | Asks a server at an address which models it has. |
| `model-choice` | Picks the model the open instance asks from now on. Its run stays. The one it asks already may be picked again, after its file was changed. |
| `model-form` | The box that keeps a model the instances may ask: its name, its address, the model's name there, and how many tokens it holds. An instance that failed for want of it goes on with Try again. |
| `models-heading` | The heading over the dashboard's section "Models", with how its things stand counted on the same line. |
| `new-instance-card` | Starts an instance, in the folder written or in a new one. |
| `new-run-form` | Starts a run of the engine the home page shows with its first words, in one press: the box for the words, and the button. |
| `notice-card` | One thing that waits for the person, and why. |
| `pairing-card` | A device being paired: the code and the link, the link's picture for a phone's camera, and the words both screens must show. A button closes it; with no code open, another makes a new one. |
| `palette-line` | One line of the command palette: a mark when the thing runs, its name, and at the other end what kind of thing it is and the keys that do the same. What a press does is the record's own (`tool`, `with`): the palette calls it, so a line here says only how it looks. |
| `pane-empty` | What an empty pane says: that nothing is open in it, what to do about that, and the keys that open the command palette. |
| `pane-mark` | One pane as a small mark, in the row that switches panes where the window is too narrow or too low to show them side by side: its number, and the mark of the thing it shows. The pane with the focus, which is the one shown, is marked as a picked page is. A press gives that pane the focus, and so shows it. |
| `pane-tab` | One tab in a pane's strip: a mark for how its thing stands, its name, cut where the strip is too narrow, and a small button that closes it. The tab its pane shows is marked as a picked page is. A press on its name shows it, and gives its pane the focus. |
| `project-card` | One project: its name, what it is, and what it uses. |
| `project-line` | One project in a line: its name, what it is, and what it uses. |
| `question-card` | A tool call that waits for the person's yes or no: what it would do, where, and the two answers. |
| `remote-card` | This Mac's remote control: a phone that scanned a QR picture. Two buttons open a code for one, each with what it lets the phone do: see only, or type as the person. While a code is open they are gone, and `remote-code-card` shows the code; the phone paired is `remote-phone-card`. |
| `remote-code-card` | The code open for a remote control: its QR picture for the phone's camera, the code, until when it works and what the phone that scans it may do, whom that phone replaces, and what its browser will say the first time. One button opens a code whose link names the Mac's address instead of its name, for a phone that does not find the name; the other closes the code. |
| `remote-phone-card` | The phone that is this Mac's remote control: its name, what it may do, the button that changes that (to watch only, or to remote control), and the button that revokes it, behind a dialog that asks first. |
| `running-line` | One thing that runs, as a line in the window's frame: a mark for how it stands, its name, and what it is doing or wants now, cut to one line. A press opens it in the workspace: as a tab of the pane that has the focus, or where it is a tab already. |
| `runs-heading` | The heading over the dashboard's section "Engine runs", with how its things stand counted on the same line. |
| `server-card` | This app as a server: whether it is on and where it is reached, the buttons that turn it on or off and pair a device, and, while it is on, whether paired devices may start instances and answer their questions, and what they may do with the sessions here: see them, type into them, open them. |
| `session-kind` | One kind of session to start: a button with its name. The new session works in the home folder (in a browser page, its Linux machine's own), and is the one the page shows. |
| `session-line` | One session in a list (the server page lists them all): what it runs and where, how it stands, where its program runs and (in a browser page) what its Linux machine uses, and the buttons that open it, stop it, and remove it (behind a dialog that asks first, since removing one that runs ends its program). |
| `session-place` | The heading over the kinds of session to start, with where one started here runs. |
| `session-terminal` | The open session: its name and how it stands, its terminal, which takes the keyboard when pressed and the height its column has left, and under it the line that says how it stands, with the button that stops its program and the one that takes the session away (behind a dialog that asks first, since taking away one that runs ends its program). |
| `sessions-heading` | The heading over the dashboard's section on the server, with how its things stand counted on the same line. |
| `start-button` | The button that starts a new instance, where its folder cannot be chosen, and why it cannot. |
| `starting-line` | The line under the instances' heading: where they run, and, while none is shown, what to do about it. |
| `stat-tile` | One figure of the dashboard's summary: a number to read from across the room, and under it what it counts. Tinted while what it counts needs the person. A press goes where the counted things are. |
| `state-line` | One thing the app keeps, in a line: the name it is kept under, whether it is a document or a file, and how large it is. |
| `status-card` | One kind of thing the app keeps, and how many of it. |
| `thing-tile` | One thing as a tile, the same for every kind of thing the dashboard and the home page show: a run, a session, a Linux machine, a device, a model, an engine. Change this file and every tile changes. Its mark and tint say how the thing stands, its name and one line under it say the rest, and a press opens it (`go-to`, with what the record says it leads to). |
| `token-row` | One value the app is drawn with: its name and what it is for on one side; on the other, the layer it comes from and the value itself, changed in place. A colour has a picker beside it. |
| `turn-line` | One thing that happened in a run: who said or did it, what they said, and what came back. |

The workspace's panes (the element `workspace`) are drawn by the app, not by a
page's file. Rust (`crates/app/src/workspace/`): the tree of splits and where
each pane goes, a pane's edge and its strip's ground, the dividers and the
pointer's drag of one, which pane has the keyboard, and showing one pane alone
where they do not fit. Markdown: what a pane holds, these components, each
filled from its object, and yours to change as any component is.

| In a pane | Component | Object |
|---|---|---|
| a tab of its strip | `pane-tab` | `pane-tabs` |
| a mark of the row that switches panes | `pane-mark` | `panes` |
| what an empty pane says | `pane-empty` | `pane-empty` |
| what an empty pane offers to start | `session-kind` | `session-kinds` |
| an instance's run, a line each | `turn-line` | `turns` |
| an instance's question | `question-card` | `question` |
| an instance's panel, with the box that tells it more | `instance-panel` | `instance` |
| an artifact's text | `artifact-card` | `artifacts` |

A session's terminal in a pane is the element `terminal` itself, as large as
the pane; a page in a pane is that page's own file.

## Pages

One file each in `ui/pages/`: a section per region (`header`, `left`,
`content`, `right`, `footer`), its lines in order. `dry --page <name>` opens one by its name.

Three pages are pinned (`PINNED` in `crates/core/src/ui/check.rs`): they
always exist, keep their names, and stand in the same places of the page
list, the dashboard first, home second, settings last. No tool takes one
away; what one shows is changed with `save_ui`, and `reset_page` puts it
back as shipped.

- `dashboard`: the page the app opens on, at every start. It shows how
  everything stands (what needs you, what runs, the Linux machines, the
  server and its devices, the models, the engines), a tile each, and a
  press on a tile opens the thing.
- `home`: one engine's page, where the work with it is done. It shows the
  engine, a box that starts a run of it with its first words, its runs
  newest first, and the open run with its question, its message box and
  its artifacts.
- `settings`: every value a person may change, the look, the pet, the
  themes and each colour and size. The pages under it show the models,
  the keys in force and everything the app keeps.
 A page in a folder is under the page of
the folder's name: `settings/general.md` is under `settings.md`, which must
be there. Where a page is gives its `breadcrumb` and its place in the list.

| Page | Regions |
|---|---|
| `agents` | content |
| `chat` | content |
| `dashboard` | content |
| `gallery` | content |
| `home` | content, right |
| `instance` | content, right |
| `server` | content, right |
| `settings` | content, right |
| `workspace` | content |
| `settings/keys` | content, right |
| `settings/models` | content, right |
| `settings/pairing` | content, right |
| `settings/state` | content, right |

Pages, components and objects can also be added while the app runs
(`save_ui`), with no build: the same files, checked the same way, kept in
`state/`.
