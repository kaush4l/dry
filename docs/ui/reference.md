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
| indented `- order: newest first` under it | the one added last stands first; also `oldest first`, or a value: `year`, `year, highest first`. Left out, they stand as they were added |
| indented `- only: seen = no` under it | only those of which that is so; written again, all must be |
| `{count films}`, `{count films, seen = no}` | on a page, inside any words: how many there are |
| `{title}` | in a component: the record's value; left out when blank |
| `{id}` | in a component: the record's id, as words |
| `- form: projects` | on a page: fills in an object, a field for each value, and adds it |
| `- change: preferences.theme` | on a page: changes that one value at once, with no button |
| `- change: films.seen` | in a component: the same, for the record shown; the value's kind makes the control |
| `- form` | in a component: the same, for the record shown |
| indented `- field: Title` | only these fields, in this order; the name is the value's |
| indented `- button: Add` | the words on the form's button (`Save` when left out) |
| `- call: remove` | in a component, with nothing inside: the button removes the record shown |

A file never sets a colour, a size or a corner: those are the root's (tokens,
frame). A difference needs a name: a new look in the element's file, which
every page then has. Nor does it say what happens in a narrow window: the app
does that (see the frame).

## Root: tokens

In `themes/default/theme.toml`; every theme sets only what it changes. The
app applies them to everything at once (`bridge.rs`). Each text style is a
name in these tokens: `font-scale-title`, `font-weight-title`. The font the
person picks (`set-preferences`, `font`) goes over the theme's, but for code.

| Token | For | Default (light) |
|---|---|---|
| `color-background-body` | Window behind everything | `#E4E8EA` |
| `color-background-surface` | Cards, panels and inputs | `#FFFFFF` |
| `color-background-muted` | Quiet fills: table headers, idle chips | `#0E12160A` |
| `color-text-primary` | Body text | `#15181B` |
| `color-text-secondary` | Hints and labels | `#59616A` |
| `color-text-disabled` | Disabled text | `#9AA3AB` |
| `color-text-accent` | Links and active navigation text | `#0A7168` |
| `color-accent` | Primary buttons and the focus ring | `#16191C` |
| `color-accent-hover` | Primary buttons under the pointer | `#2C3136` |
| `color-accent-muted` | Selection and active fills | `#16191C12` |
| `color-on-accent` | Text and icons on the accent | `#FFFFFF` |
| `color-border` | Hairlines between parts | `#14171A17` |
| `color-border-control` | Edges of inputs and controls | `#7D8894` |
| `color-overlay-hover` | Wash over anything under the pointer | `#14171A0A` |
| `color-success` | Done, passed, saved | `#1B8553` |
| `color-warning` | Needs attention | `#A86400` |
| `color-error` | Failed or not allowed | `#D0304A` |
| `color-shadow` | Shadows under raised panes | `#0E1A2024` |
| `color-glow` | What is alive: the light behind the canvas, the typing caret, and the mark of what works | `#2FA79B` |
| `color-glass` | Glass tint; its alpha is how clear the glass is | `#FAFBFBF5` |
| `color-glass-edge` | The rim of glass, where light catches it | `#FFFFFFE6` |
| `color-card` | A card on the work canvas: a lighter tint over its glass, with no blur of its own | `#FFFFFFCC` |
| `color-highlight` | The bright line along a glass surface's top edge, where light catches it | `#FFFFFF` |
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
| `radius-sm` | Corners of a small surface (px) | `8` |
| `radius-md` | Corners of a medium surface (px) | `12` |
| `radius-lg` | Corners of a large surface (px) | `18` |
| `font-size-body` | Size of all text the app writes; every scale below is times this (px) | `15` |
| `font-size-code` | Size of code and other fixed-width text (px) | `12.5` |
| `font-family-body` | Font of all text the app writes: its family's name, until the person picks one | `Amarante` |
| `font-family-title` | Font of the names of pages and of their parts; same is the font of all text | `same` |
| `font-family-code` | Font of code and terminals: one whose letters are all as wide | `JetBrains Mono` |
| `font-scale-small` | Size of quieter words, such as what a row is about (times all text's) | `0.875x` |
| `font-scale-note` | Size of the smallest words: hints and notes (times all text's) | `0.75x` |
| `font-scale-label` | Size of a card's title, and of a name over a few lines or in a tile (times all text's) | `1x` |
| `font-scale-heading` | Size of a heading over cards (times all text's) | `1x` |
| `font-scale-section` | Size of the name of a page's part (times all text's) | `1.25x` |
| `font-scale-title` | Size of a page's name (times all text's) | `1.7x` |
| `font-scale-stat` | Size of a number in a tile (times all text's) | `1.9x` |
| `font-scale-figure` | Size of a number on its own, or of the one sentence of a page (times all text's) | `1.35x` |
| `font-scale-clock` | Size of the clock's hour (times all text's) | `3.6x` |
| `font-weight-body` | How bold all text is, unless it is one of those below | `regular` |
| `font-weight-label` | How bold a card's title is, and a name over a few lines or in a tile | `medium` |
| `font-weight-heading` | How bold a heading over cards is | `semibold` |
| `font-weight-section` | How bold the name of a page's part is | `semibold` |
| `font-weight-title` | How bold a page's name is | `semibold` |
| `font-weight-stat` | How bold a number in a tile is | `medium` |
| `font-weight-figure` | How bold a number on its own is | `semibold` |
| `font-weight-clock` | How bold the clock's hour is | `medium` |
| `line-height-body` | A line's height in all text (times its letters' size) | `1.618034x` |
| `line-height-title` | A line's height in a page's name (times its letters' size) | `1.25x` |
| `line-height-clock` | A line's height in the clock's hour (times its letters' size) | `1.1x` |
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
| `left` | 240 | 160 | 420 | yes | no | pages, running |
| `content` | the rest | 320 | — | — | — | — |
| `right` | 280 | 240 | 480 | yes | no | — |
| `footer` | 44 | — | — | — | — | — |

## Root: the panes (`ui/panes.md`)

One section per pane inside a page whose edge can be dragged. It says `width`
(it stands beside another) or `height` (over or under one), in px or as a
share of the room (`40%`); `min` and `max`, px; `leaves`, the least px that
stay for what is beside it; and `folds: yes` when it can be put away. Of the
panes of one screen, the last written narrows first. A double click on the
edge gives the size here back.

| Pane | Opens | Min | Max | Leaves | Folds |
|---|---|---|---|---|---|
| `chat-talk` | 44% wide | 320 | 1400 | 360 | no |
| `chat-files` | 190 wide | 140 | 560 | 360 | yes |
| `chat-terminal` | 30% high | 100 | 1200 | 180 | yes |
| `chat-beside` | 45% wide | 300 | 1400 | 300 | no |
| `chat-pinned` | 260 high | 80 | 900 | 260 | no |
| `agents-list` | 220 wide | 150 | 480 | 340 | no |
| `columns-narrow` | 312 wide | 220 | 640 | 380 | no |
| `quests-beside` | 420 wide | 340 | 900 | 440 | no |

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
| `cmd-3` | `set-preferences` | page: super-agent |
| `cmd-4` | `set-preferences` | page: agents |
| `cmd-5` | `set-preferences` | page: models |
| `cmd-6` | `set-preferences` | page: server |
| `cmd-7` | `set-preferences` | page: settings |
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

## Root: the prompt (`ui/prompt.md`)

What the shell in the app's own Linux machine writes before each command: its
parts, in order (`folder`, `branch`, `exit-code`, `time`, `text: words`). The
person's `state/prompt.md`, written the same way, is used in its place. On a
computer the shell's prompt is the person's own.

| Part | `color` |
|---|---|
| `folder` | `color-terminal-cyan` |
| `branch` | `color-terminal-green` |
| `exit-code` | `color-terminal-red` |
| `text: ⇒` | `color-terminal-magenta` |

## Root: the icons (`ui/icons.md`)

Which picture each sign of the app is. Code names the sign.

| Sign | Picture |
|---|---|
| `done` | `check` |
| `not-done` | `square` |
| `open` | `chevron-down` |
| `closed` | `chevron-right` |
| `back` | `arrow-left` |
| `close` | `close` |
| `stuck` | `close` |
| `left-out` | `close` |
| `not-tried` | `minus` |
| `again` | `rotate-ccw` |
| `said` | `message-square` |
| `new` | `plus` |
| `warning` | `triangle-alert` |
| `file` | `file` |
| `seen` | `eye` |
| `step-back` | `chevron-left` |
| `step-on` | `chevron-right` |
| `show-files` | `panel-left-open` |
| `hide-files` | `panel-left-close` |
| `show-terminal` | `panel-bottom-open` |
| `hide-terminal` | `panel-bottom` |
| `dictate` | `mic` |
| `cannot-dictate` | `mic-off` |
| `listen` | `ear` |
| `cannot-listen` | `ear-off` |
| `read-aloud` | `volume-2` |
| `cannot-read-aloud` | `volume-x` |
| `send` | `arrow-up` |
| `page-dashboard` | `layout-dashboard` |
| `page-chat` | `message-square` |
| `page-super-agent` | `sparkles` |
| `page-agents` | `bot` |
| `page-models` | `cpu` |
| `page-server` | `server` |
| `page-runs` | `activity` |
| `page-workspace` | `columns-2` |
| `page-settings` | `settings-2` |
| `page-keys` | `keyboard` |
| `page-pairing` | `smartphone` |
| `page-permissions` | `shield-check` |
| `page-state` | `database` |
| `page-parts` | `folder` |
| `page-own` | `file-text` |
| `a-theme` | `palette` |
| `a-font` | `type` |
| `a-pet` | `cat` |
| `a-terminal` | `terminal` |

## Root: the words (`ui/words/`)

What the app and its pages say, each under a key, a file for each language:
English (`ui/words/en.md`), Español (`ui/words/es.md`). Every file has every key, and the same `{places}` to
fill in; the build checks both, so a new language is one more file. The
preference `language` picks one.

A file of `ui/` points at a word by its key in braces, `- label.heading:
{home.its-runs}`: the section, a dot, the name. A key that is not there is
refused. Words may also be written where they show, `- label.heading: My
runs`, as a page of a person's own does. In a component a word may have
values of the record in it, `Remove {name}?`. The field of a form is the
value its key ends in: `- field: {model-form.address}` asks for `address`. A
page's title is the word `pages.` and its name, when there is one.

The person's own words are `state/words/en.md`, written the same way with
only the lines they change. They go over these at the next refresh; a line
that does not fit is left out, and said.

| Key | English |
|---|---|
| `chat.title` | Chat |
| `chat.here` | on this computer |
| `chat.in-browser` | in this browser |
| `chat.clear` | Clear |
| `chat.say` | Say something. Enter sends. |
| `chat.send` | Send |
| `chat.turn-chat` | Waits for the chat with {who}, which changes the app now |
| `chat.turn-elsewhere` | Waits for another window, which changes the app now |
| `chat.reading` | Reading {name}… |
| `chat.prompt-length` | Prompt length: {length} |
| `chat.goal` | Its goal: {goal} |
| `chat.open` | Open: {open} |
| `chat.last-actions` | Its last {actions} calls, in the room of {room} tokens there is for them; at most {most}. {left} before them have left the prompt and are kept. |
| `chat.length-counted` | {tokens} tokens |
| `chat.length-guessed` | about {tokens} tokens |
| `chat.length-of` | {length} of {window} |
| `chat.length-unknown` | unknown |
| `chat.prompts-sent` | Prompts sent for the last request: {count} |
| `chat.engine-stopped` | It stopped: {problem} |
| `chat.not-an-agent` | The model does not answer in the way an agent must. Use another model. |
| `chat.why` | Why |
| `chat.file-refused` | Your own file is not used until this is put right; the one that comes with the app is. {problem} |
| `chat.you-stopped` | You stopped it. |
| `chat.allow` | Allow |
| `chat.refuse` | Refuse |
| `chat.asks` | The model asks for this: {tool}. Nothing is done before you say so. |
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
| `chat.about-system` | agents/{name}/agent.md, after its metadata. Sent as # You. |
| `chat.about-response` | Response: responses/{name}.md, written as {format}. Sent as # How you answer. |
| `chat.about-inference` | Who answers, from the settings. The prompt's length is counted by the model's own tokenizer. |
| `chat.about-tools` | The first ones stand in # Tools. The others come with a skill, under # Open, while it is open. |
| `chat.about-skills` | Skills. The model opens and closes them; a closed one is a line in # Skills. |
| `chat.no-skills` | No skills for this agent. |
| `chat.skill-open` | (open) |
| `chat.measured` | prompt length |
| `chat.stop` | Stop |
| `chat.stopping` | Stopping… |
| `chat.others-turn` | {name} is still working. It takes one request at a time. |
| `chat.tab-design` | Design |
| `chat.folder` | Its folder: {path} |
| `chat.folder-empty` | Nothing in it yet. |
| `chat.in-the-prompt` | open |
| `chat.getting-ready` | Getting the place it works in ready… |
| `chat.tab-chat` | Chat |
| `chat.tab-preview` | Preview |
| `chat.tab-files` | Files |
| `chat.tab-terminal` | Terminal |
| `chat.tab-runs` | Running |
| `chat.open-files` | Open files |
| `chat.no-instance` | No instance runs yet. The first command starts one; files wait for it here. |
| `chat.instance-stopped` | The instance does not run. The next command starts it. |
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
| `chat.answers-here` | Something answers on port {port} of this computer. |
| `chat.open-in-browser` | Open in your browser |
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
| `chat.fold-files` | Put the files away |
| `chat.unfold-files` | Show the files |
| `chat.fold-terminal` | Put the terminal away |
| `chat.unfold-terminal` | Show the terminal |
| `chat.hide-prompt` | Put it away |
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
| `canvas.moment` | Moment {at} of {all}: {what} |
| `canvas.follow` | Follow the run |
| `canvas.no-run` | Nothing has run yet. Ask the agent something, and this follows what it does. |
| `canvas.no-scene` | no scene is about this |
| `canvas.not-kept` | not kept |
| `canvas.no-drawing` | no drawing {name} |
| `canvas.next` | What comes next? |
| `canvas.right` | Right: {what}. {right} of {all} so far. |
| `canvas.wrong` | It was another: {what}. {right} of {all} so far. |
| `connect.what-dry-is` | dry is a chat with an agent that writes files, runs programs in a sandbox (or on this computer, if you choose that in Settings), and changes this app's pages when you ask. |
| `connect.what-dry-is-in-a-sandbox` | dry is a chat with an agent that writes files, runs programs in a sandbox, and changes this app's pages when you ask. |
| `connect.chat-api` | Chat completions |
| `connect.messages-api` | Messages |
| `connect.address` | Address |
| `connect.address-hint` | https://… or http://127.0.0.1:…, most end in /v1 |
| `connect.key` | Key, if the server asks for one |
| `connect.key-hint` | Leave empty for a server that needs none |
| `connect.not-a-key` | That is not a key: a key has no spaces or accented letters inside it. |
| `connect.key-in-page` | The key is held in this page's memory and sent to that server only. It is gone when you reload or close the page. It cannot be kept here: every page at {site} shares this browser's storage, and any of them could read it. |
| `connect.key-in-app` | The key is held in memory and sent to that server only. It is gone when the app is closed, unless you keep it. |
| `connect.keep-key` | Keep it with your passwords |
| `connect.key-not-kept` | The password store did not take the key. It is held until the app is closed. |
| `connect.find` | Find its models |
| `connect.asking` | Asking the server for its models… |
| `connect.filter` | Find by name |
| `connect.privacy` | What you send, and what the agent reads to answer, goes to the model you use, and nowhere else. |
| `connect.before-here` | Your browser may ask whether this page may reach devices on your network: allow it. |
| `connect.never-from-here` | This browser lets no web page reach a model on your computer. Use a hosted server with a key, another browser such as Chrome or Firefox, or dry's Mac app. |
| `connect.not-an-address` | That is not an address: it is a name or a number, such as 127.0.0.1:1234 or https://models.example.com/v1. |
| `connect.key-needs-https` | Nothing was sent. {server} is plain http to another computer, where anyone on the way could read the key. Use its https:// address, or leave the key empty. |
| `connect.nothing-here` | Nothing answers at {server}. Start the model's server on this computer, and check the number after the colon. |
| `connect.nothing-there` | Nothing answers at {server}. Check the address and your connection. |
| `connect.not-allowed` | Your browser has not allowed this page to reach {server}. Open the site settings beside the page's address, allow local network access, then try again. |
| `connect.plain-from-https` | Your browser did not let this page reach {server}: it is plain http on another computer, and this page is https. Use an https:// address, or dry's Mac app. |
| `connect.closed-to-pages` | {server} is running, but does not accept this page. In the server's settings turn on CORS for {site}, restart it, then try again. |
| `connect.redirected` | {server} sends its visitors on to another address. That is not followed, so your key goes nowhere else. Type the address it leads to. |
| `connect.key-wanted` | {server} asks for a key. Type its address and the key. |
| `connect.key-refused` | {server} did not accept the key. Check that it is whole, still valid, and for this server. |
| `connect.key-next` | It asks for a key. Type it above. |
| `connect.not-found` | {server} answers, but has no list of models there. Most addresses end in /v1. |
| `connect.refused` | {server} answered with an error ({status}). |
| `connect.not-an-answer` | Something answers at {server}, but not as a model's server does. Check the address. |
| `connect.no-models` | {server} answers, and has no model. Load one there, then try again. |
| `connect.said` | It says: {words} |
| `connect.first` | Add a model first: nothing was sent. |
| `connect.first-key` | Type its key first: nothing was sent. |
| `connect.first-yes` | Say yes to it first: nothing was sent. |
| `connect.examples` | Something to begin with. A press puts it in the box below. |
| `connect.example-program` | Write a small Python program that prints the first 20 prime numbers, run it, and show me what it printed. |
| `connect.example-answer` | Compare three ways to make coffee in a table: how long each takes, what it needs, and how it tastes. |
| `connect.example-page` | Make a page in this app where I can keep a list of books to read. |
| `connect.without` | With no model there is still a Linux shell to try: open the Server page and press New instance. |
| `connect.none-here` | No model runs on this computer. Start your model's program and look again, or type the address of one elsewhere. |
| `connect.all-forbidden` | This browser lets the page reach nothing on this computer. Allow the local network in the site settings beside the page's address, then look again. |
| `connect.too-long` | {server} refused what was sent as too long. Set how much this model holds lower, on the page Models. |
| `agents.new` | New agent |
| `agents.about-new` | An agent of its own: what it is told, what it may use, its chat and its memory. |
| `agents.new-name` | Its name: letters, digits, - and _ |
| `agents.new-about` | What it is for, in one line |
| `agents.make` | Make it |
| `agents.cancel` | Cancel |
| `agents.attention` | Needs attention |
| `agents.unreadable` | Its file cannot be read |
| `agents.cannot-start` | It cannot start |
| `agents.without` | It works without what cannot be read |
| `agents.not-given` | Some of what an agent can be given cannot be read |
| `agents.gone` | It is not there, or its file cannot be read. |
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
| `agents.not-set` | not set |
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
| `agents.about-skills` | Know-how it opens when it needs it, and the tools that go with it. |
| `agents.always` | Always at hand |
| `agents.about-always` | Skills that are in every prompt, whole. |
| `agents.artifacts` | Artifacts |
| `agents.about-artifacts` | Tools, skills and words that belong together, given at once. |
| `agents.from-artifact` | It has this from the artifact {name}. {about} |
| `agents.tools` | Tools |
| `agents.about-tools` | What it can do besides answer. Its reply is always there. |
| `agents.some-on` | {on} of {all} on |
| `agents.no-such-tool` | The app has no tool of this name. |
| `agents.tools-by-skill` | Each skill brings its own tools, while it is open. |
| `agents.how-it-works` | How it works |
| `agents.phases` | Phases |
| `agents.about-phases` | Its file names the phases {names}. Work goes in none any more, so the line does nothing. What they asked for can stand in its instructions. |
| `agents.about-waits` | It was to wait for your word after {names}. Work goes in no phases any more, and nothing would hold it there. Say in its instructions what it is to ask you, then take the line out. |
| `agents.take-out` | Take it out |
| `agents.retries` | Second tries |
| `agents.about-retries` | How often it may answer again when an answer cannot be read. |
| `agents.folder` | Folder |
| `agents.about-folder` | Where its files and commands are, from the home folder of the place it works in. |
| `agents.place` | Works in |
| `agents.about-place` | A sandbox reaches nothing of yours. On this computer it has all of it: its files stay in its folder, but a command can do whatever you can, so it asks you first unless Settings say never. |
| `agents.about-place-sandbox` | A sandbox reaches nothing of yours. Agents work in no other place here. |
| `agents.the-apps-place` | As in Settings ({name}) |
| `agents.place-sandbox` | Sandbox |
| `agents.place-computer` | This computer |
| `agents.saved` | Kept |
| `agents.chat` | Chat with it |
| `agents.duplicate` | Duplicate |
| `agents.about-duplicate` | The same agent under another name, with an empty chat and an empty memory. |
| `agents.delete` | Delete |
| `agents.about-delete` | Delete {name}? It goes, with its chat and its memory, and so does every agent on its team. Its files stay in its folder. This cannot be undone. |
| `agents.about-delete-shipped` | Put {name} back as it came with the app? What you changed goes, and this cannot be undone. Its chat, its memory and its files stay. |
| `agents.keep` | Keep it |
| `agents.is-working` | It is working now. Stop it on the chat page first. |
| `agents.in-a-mission` | The mission {mission} has one of it at work. It can be deleted once that one is done. |
| `agents.more` | More |
| `agents.about-more` | How it thinks, what it can use, how it works |
| `quests.no-computer` | A mission works in a folder of a computer, and here there is none. Open dry on your computer, or a dry that one serves, to begin one. |
| `quests.begin-yes` | In its own folder it writes, runs commands and starts servers without asking; nothing outside it, nothing sent anywhere. It uses your plan until you stop it. |
| `quests.mission-proposes` | What could come next |
| `quests.mission-run` | Open what it made |
| `quests.mission-end` | Close it again |
| `quests.say` | What do you want done? |
| `quests.give` | Give |
| `quests.try-explain` | Explain how this folder works |
| `quests.try-test` | Write a test for what has none |
| `quests.try-page` | Make a page that shows my projects |
| `quests.needs-you` | Needs you ({count}) |
| `quests.show-all` | Show all {count} |
| `quests.show-fewer` | Show fewer |
| `quests.no-model` | There is no model to think with, so nothing is worked on yet. |
| `quests.cannot-hold` | This computer cannot hold commands to the mission's folder, so each one waits for your yes. Why: {why} How to mend it: docs/super-agent.md, section 10. |
| `quests.waits` | waits for you |
| `quests.stopped` | stopped by you |
| `quests.wrong` | It could not go on: {why} |
| `quests.yes` | Yes |
| `quests.no` | No |
| `quests.close` | Close |
| `quests.go-on` | Go on |
| `quests.forget` | Forget it |
| `quests.answer` | The answer |
| `quests.made` | What was made |
| `quests.proved` | How it was proved |
| `quests.chosen` | What was chosen for you |
| `quests.open` | What is open |
| `quests.you-asked` | What you asked |
| `quests.needs-none` | Nothing needs you. |
| `quests.needs-one` | 1 needs you. |
| `quests.needs-many` | {count} need you. |
| `quests.at-work-none` | none is at work now |
| `quests.at-work-one` | 1 is at work now |
| `quests.at-work-many` | {count} are at work now |
| `quests.its-model` | its model |
| `quests.gets-ready` | takes its next step |
| `quests.in-line` | in line for {what} |
| `quests.plan-is-full` | the plan of {what} is used up: it goes on by itself on {when} |
| `quests.plan-is-full-now` | the plan of {what} is used up: it goes on by itself |
| `quests.asked-now` | waits for {what} to answer |
| `quests.thinks-now` | {what} is thinking |
| `quests.writes-now` | {what} is writing |
| `quests.runs-now` | runs {what} |
| `quests.says-nothing` | nothing from {what} |
| `quests.stop` | Stop |
| `quests.minutes` | {minutes} min |
| `quests.none-yet` | no call yet |
| `quests.sign-good` | seen and good |
| `quests.sign-now` | at work |
| `quests.sign-waits` | waits its turn |
| `quests.sign-untried` | made, and not tried |
| `quests.sign-stuck` | could not go on |
| `quests.sign-again` | put to it again |
| `quests.sign-next` | to come |
| `quests.tell` | Say it |
| `quests.sign-left` | left out, as you wanted |
| `quests.sign-said` | your own words |
| `quests.role-super-agent` | Super agent |
| `quests.sign-made` | made, not tried yet |
| `quests.sign-you` | needs you |
| `quests.sign-wrong` | found wrong |
| `quests.sign-off` | stopped |
| `quests.sign-did` | it worked |
| `quests.sign-failed` | it did not work |
| `quests.steps` | Steps |
| `quests.files` | Files |
| `quests.thousands` | , |
| `quests.seconds` | {seconds} s |
| `quests.stop-all` | Stop all |
| `quests.what-next` | What comes next |
| `quests.you-said-since` | You said since, and that counts first |
| `quests.last-did` | Its last: {what} |
| `quests.calls-one` | 1 call |
| `quests.calls-many` | {count} calls |
| `quests.files-one` | 1 file |
| `quests.files-many` | {count} files |
| `quests.see-prompt` | See its prompt |
| `quests.tokens` | {tokens} tokens |
| `quests.no-prompt` | No prompt of it is kept. |
| `quests.what-is-in-it` | What is in it |
| `quests.read-whole` | Read it whole |
| `quests.only-last` | Only the last prompt is kept whole. |
| `quests.part-instructions` | Instructions |
| `quests.part-tools` | Tools |
| `quests.part-skills` | Skills |
| `quests.part-task` | Task |
| `quests.part-task-about` | the task and your words |
| `quests.part-context` | Open |
| `quests.part-context-about` | its skills, files and results |
| `quests.part-goal` | Goal |
| `quests.part-gave` | What its calls gave |
| `quests.part-you` | What you said |
| `quests.part-from-app` | What the app says |
| `quests.part-history` | Done so far |
| `quests.part-history-about` | its calls, a line each |
| `quests.part-said` | Said before |
| `quests.part-said-about` | your words and its answers |
| `quests.part-now` | Now |
| `quests.part-room` | Room |
| `quests.part-format` | Answer format |
| `quests.lines` | {count} lines |
| `quests.file-new-bare` | new |
| `quests.file-gone` | gone |
| `quests.file-changed-bare` | changed |
| `quests.to-the-letter` | The words above of whoever tried it, to the letter. |
| `quests.fact-goal` | Its goal |
| `quests.port` | port {port} |
| `quests.fact-folder` | Folder |
| `quests.about-calls` | about {count} calls |
| `quests.actions` | Actions |
| `quests.all-steps` | Show all {count} steps |
| `quests.before-not-known` | How the folder was before is not known, so no change is counted. |
| `quests.by-tools` | Made by tools |
| `quests.by-whom` | By whom |
| `quests.changed-by` | Changed by {who} · {time} |
| `quests.changed-of` | {count} of {all} changed |
| `quests.far-begins` | A new task is given on the computer that works on them. From here you can say something to one, answer it, stop it and have it go on. |
| `quests.far-not-yet` | The computer has not said yet what goes on there. |
| `quests.features` | What it is to have |
| `quests.full-of` | {share}% of {window} |
| `quests.has-ended` | ended |
| `quests.how-it-stands` | how it stands |
| `quests.in-your-browser` | Open in your browser |
| `quests.is-done` | done |
| `quests.is-held` | held |
| `quests.its-prompts` | Its prompts |
| `quests.its-speed` | Speed |
| `quests.its-step` | Its step |
| `quests.it-asks` | asks |
| `quests.it-called-back` | What it said at the end |
| `quests.it-can-open` | It is not open now. |
| `quests.it-runs` | runs |
| `quests.it-runs-at` | It runs at {address}. The app shows no page of another program in its own window. |
| `quests.it-says` | It says |
| `quests.it-starts` | It is being started. |
| `quests.last-of` | The last {last} of {count} |
| `quests.lines-one` | 1 line |
| `quests.log` | Log |
| `quests.made-of` | {made} of {all} |
| `quests.may-run` | may this run on your computer? |
| `quests.is-ending` | is being stopped |
| `quests.own-answer` | Or write your own answer |
| `quests.own-send` | Answer |
| `quests.mission-rests` | rests |
| `quests.model-calls` | Model calls |
| `quests.more-files` | {count} more, as they were |
| `quests.more-lines` | {count} lines more |
| `quests.nothing-runs` | Nothing runs now. |
| `quests.not-said-how` | Nobody has said yet how it is opened. |
| `quests.no-answer` | No answer: {why} |
| `quests.no-file-yet` | There is no file yet. |
| `quests.no-picture` | No browser drew it here, so there is no picture. Open it in your browser. |
| `quests.no-text` | It is no text, or it is gone, so its lines are not shown. |
| `quests.others` | Others |
| `quests.plan-not-known` | How full the plan is, nobody said. |
| `quests.preview` | Preview |
| `quests.prompt-after` | Prompt {step} |
| `quests.prompt-before` | Prompt {step} |
| `quests.prompt-full` | prompt {share}% full |
| `quests.prompt-of` | Prompt {step} of {steps} · {time} |
| `quests.read-wrote` | {read} tokens read, {wrote} written |
| `quests.same-line` | 1 line the same |
| `quests.same-lines` | {count} lines the same |
| `quests.share` | {share}% of the work |
| `quests.say-about-it` | Say something about it |
| `quests.say-to-it` | Say something to it |
| `quests.seen-by` | Seen: {what} |
| `quests.seen-when` | To be seen by: {what} |
| `quests.sign-seen` | was opened |
| `quests.size-large` | large |
| `quests.size-middle` | middle |
| `quests.size-small` | small |
| `quests.speed` | {count} tokens/s |
| `quests.status-done` | Done |
| `quests.status-next` | Next |
| `quests.status-now` | Now |
| `quests.status-proof` | Proof |
| `quests.status-stuck` | Stuck |
| `quests.terminal` | Terminal |
| `quests.the-app` | The app |
| `quests.the-plan` | The plan it is paid by |
| `quests.the-way` | How it goes about it |
| `quests.time-of-models` | Time of the models |
| `quests.tokens-guessed` | about {tokens} tokens |
| `quests.took-of` | {took} of about {count} calls |
| `quests.waits-for-its-own` | waits for those who work for it |
| `quests.went-wrong` | failed |
| `quests.what-it-is` | What it is to be |
| `quests.what-it-took` | What its answer took |
| `quests.what-was-seen` | What was learnt |
| `quests.window-not-known` | how much its model holds is not known |
| `quests.you-name` | You |
| `panes.edge` | Edge of {name}: arrows move it, Backspace gives the first size back |
| `panes.state-needs-you` | needs you |
| `panes.state-working` | working |
| `panes.state-waiting` | waiting |
| `panes.state-failed` | failed |
| `panes.state-ended` | ended |
| `voice.not-built` | This system cannot do it in this app yet. |
| `voice.not-an-app` | The app runs outside an app folder, where the system lets no program use the microphone. Build it with scripts/app.sh and open that one. |
| `voice.not-said` | This build does not say what it wants the microphone for ({given} is missing), so the system would close it. Build it with scripts/app.sh. |
| `voice.not-in-this-browser` | This browser cannot do it. |
| `voice.not-trusted` | The browser lets a page use the microphone only on this computer or over https. |
| `voice.microphone-off` | The microphone is not allowed. It can be allowed in the privacy settings of the system or of the browser. |
| `voice.recognition-off` | Turning speech into words is not allowed. It can be allowed in the privacy settings of the system. |
| `voice.no-microphone` | There is no microphone. |
| `voice.not-this-language` | {given} is not turned into words on this device. Pick another language in the settings, or add it in the system's dictation settings. |
| `voice.no-voice` | There is no voice on this device. |
| `voice.not-agreed` | You have not said yes to your sound going to {given}. Press the microphone again to be asked. |
| `voice.not-reached` | What turns speech into words was not reached. |
| `voice.not-fetched` | {given} is not on this device yet. It is fetched on the page Models. |
| `voice.no-key` | The key it needs is to be in the variable {given}, and it holds none. Set it, and start the app again. |
| `voice.not-in-a-page` | Not in a page: {given} |
| `voice.slow-to-hear` | a page has one thread, so 12 seconds of speech take 2.5 seconds, and the page stands still meanwhile. The browser's own listener stays. |
| `voice.slow-to-speak` | a page has one thread, so speech is made slower than it is said (0.8 times), and there would be gaps. The browser's own voice stays. |
| `voice.failed` | It stopped: {given}. |
| `voice.will-ask` | The system asks for the microphone the first time. |
| `voice.dictate` | Dictate |
| `voice.stop-dictating` | Stop dictating |
| `voice.listening` | Listening. Press again or Escape to stop. |
| `voice.who-mends` | The chat's model, at {server}, is given your words to mend them before you send them. The settings turn this off. |
| `voice.level` | How loud it is |
| `voice.always-listen` | Always listen |
| `voice.about-always-listen` | Say “{wake}”, then what you want. Nothing is kept until then. |
| `voice.waiting` | Listening for “{wake}” |
| `voice.taking` | Say what you want. Silence sends it, Escape drops it. |
| `voice.command` | Command: {words} |
| `voice.stop-listening` | Stop listening |
| `voice.read-aloud` | Read replies aloud |
| `voice.stop-reading` | Stop reading |
| `voice.slower` | Slower |
| `voice.faster` | Faster |
| `voice.speed` | {speed} times |
| `voice.voice` | Voice |
| `voice.by-language` | the language's own |
| `voice.mended` | The dictated words were mended. |
| `voice.take-back` | Take it back |
| `voice.sends-away` | This browser sends the sound to its maker to turn it into words, so what you say leaves this computer. It asks only this once. |
| `voice.sends-to` | The sound goes to {server} to be turned into words, so what you say leaves this device. For that server it asks only this once. |
| `voice.listen-anyway` | Listen |
| `voice.not-now` | Not now |
| `permissions.hearing` | Hearing and speaking |
| `permissions.device` | This device |
| `permissions.agents` | Agents |
| `permissions.others` | Other machines |
| `permissions.microphone` | Microphone |
| `permissions.speech-to-text` | Speech to text |
| `permissions.speaking` | Speaking |
| `permissions.models` | Models in the app |
| `permissions.notices` | Notices |
| `permissions.screen` | Pictures of this app |
| `permissions.storage` | What the app keeps |
| `permissions.run-agents` | Agents on this device |
| `permissions.sandbox` | Sandbox |
| `permissions.commands` | Commands on this computer |
| `permissions.files` | Files on this computer |
| `permissions.programs` | Programs an agent brings |
| `permissions.terminal` | Terminal |
| `permissions.calls` | What agents may call |
| `permissions.network` | Network |
| `permissions.machine-network` | Network of a sandbox |
| `permissions.server` | Being a server |
| `permissions.connect` | Using another computer |
| `permissions.preview` | A served page, shown here |
| `permissions.ready` | Ready |
| `permissions.will-ask` | Will ask |
| `permissions.refused` | Not allowed |
| `permissions.not-here` | Not here |
| `permissions.source-system` | From this device's system. |
| `permissions.source-browser` | From the browser. |
| `permissions.source-model` | From the model {name}. |
| `permissions.source-sandbox` | From the sandbox. |
| `permissions.source-app` | From this app. |
| `permissions.ask-now` | Ask now |
| `permissions.open-settings` | Open the system's settings |
| `permissions.turn-off` | Turn off |
| `permissions.system-gives` | The system gives this, and only its settings take it back. |
| `permissions.browser-gives` | The browser gives this, and only the browser takes it back: beside the page's address, in its settings for this page. |
| `permissions.you-give` | You decide it in the app. |
| `permissions.not-told` | It does not tell this app whether it is allowed. You are asked when it is first used. |
| `permissions.microphone-ready` | It is opened only while you dictate, or while the chat always listens. |
| `permissions.microphone-asks` | You are asked the first time you dictate. |
| `permissions.microphone-unused` | The app uses the microphone only to turn speech into words, which this browser cannot do. |
| `permissions.speech-stays` | What you dictate is turned into words on this device. The sound does not leave it. |
| `permissions.speech-leaves` | The browser sends the sound to its maker to turn it into words. The app asks you before it does so. |
| `permissions.speech-asks` | You are asked the first time you dictate. |
| `permissions.speaking-ready` | Replies are read aloud only when you ask for it. It takes no permission. |
| `permissions.models-ready` | A model that hears or speaks can run in the app itself, so the sound stays on this device. You pick it in Settings; its files are fetched only after your yes. |
| `permissions.notices-ready` | The app tells you outside its window when an agent asks, is done or failed. |
| `permissions.notices-asks` | You are asked the first time an agent needs you while you look elsewhere. |
| `permissions.notices-off` | No notice is shown outside the window. The app itself still says what waits for you. |
| `permissions.notices-not-an-app` | The system shows notices only for an app in a folder of its own. Build it with scripts/app.sh and open that one. |
| `permissions.notices-in-a-tab` | This page can take no notices: a browser gives them only at an address whose certificate it knows, and on an iPhone only to a page on the home screen. The tab's name counts the agents that need you. |
| `permissions.notices-not-paired` | Notices come from the computer a page is paired with, and this one is paired with none. The tab's name counts the agents that need you. |
| `permissions.notices-page-on` | The computer this page is paired with sends notices to this device, also while the page is closed. Each shows a name and the last words, on a locked screen too. |
| `permissions.notices-page-asks` | Turned on, the computer this page is paired with sends notices to this device when an agent or a mission needs you or is done, also while the page is closed. |
| `permissions.notices-page-off` | The browser does not allow this page notices. Its settings for this page, beside the address, change that. |
| `permissions.notices-given` | You turn them on and off here, once the browser allows them. |
| `permissions.notices-on-a-phone` | A phone pauses the app when it leaves the screen, so the app could not know what to tell you. |
| `permissions.screen-ready` | An agent may look at this app's own pages, never at the rest of your screen. A page with a terminal or a pairing code asks you first. |
| `permissions.storage-folder` | It is in the app's folder on this device, and stays until you delete it. |
| `permissions.storage-page` | It is in this page's storage, and the browser keeps it when the disk runs short. |
| `permissions.storage-asks` | It is in this page's storage, and the browser may clear it when the disk runs short. Asked, it may promise to keep it; some browsers decide without asking you. |
| `permissions.run-agents-ready` | They run in the app itself. What one may do outside it is in the rows below. |
| `permissions.sandbox-ready` | A Linux machine that reaches none of your files. A command in it runs without asking you. |
| `permissions.commands-every` | A command can do all that you can. You see each one whole, and it waits for your yes. |
| `permissions.commands-once` | A command can do all that you can. Your first yes holds until the agent has answered. |
| `permissions.commands-never` | A command can do all that you can, and nobody asks you: you see it afterwards. |
| `permissions.commands-elsewhere` | Agents work in the sandbox now, but for one whose own page says otherwise. |
| `permissions.commands-nowhere` | There is no sandbox here, so an agent works only once you pick this computer, under Where agents work, or on its own page. |
| `permissions.files-ready` | An agent is given the folder you name for it, and its file tools stay in it. A command reaches everything. |
| `permissions.programs-asks` | An agent's file may name a program to start for its tools. You see it whole, and it waits for your yes. |
| `permissions.terminal-ready` | It is your own shell, with all your rights. An agent opens one only after your yes. |
| `permissions.terminal-sandbox` | It is in the sandbox, and reaches none of your files. |
| `permissions.calls-asks` | Of the app's own tools an agent calls {open} freely, {asks} after your yes and {never} never. Those you may change are listed below. |
| `permissions.network-ready` | The app reaches the models' addresses you gave and the computer you pair it with. What a sandbox reaches is in the next row. |
| `permissions.machine-network-on` | These may fetch software from the package hosts on your list, from their next start: {names}. A command there asks nobody. The tool allow_machine_network, on the command line, takes it back. |
| `permissions.machine-network-off` | No sandbox reaches a network until you let it, each by itself, with the tool allow_machine_network on the command line. |
| `permissions.server-on` | It is on: the devices you paired reach this app. The page Pairing turns it off. |
| `permissions.server-starting` | It is switched on and has not started yet, so no other device reaches this app. |
| `permissions.server-failed` | It is switched on and could not start, so no other device reaches this app: {why} Turn it off and on to try again, on the page Pairing. |
| `permissions.server-off` | It is off, so no other device reaches this app. The page Pairing turns it on. |
| `permissions.connect-ready` | The app reaches another computer once you pair it with one, on the page Pairing. |
| `permissions.nearby` | The system may ask you once about devices on your network. It tells no app the answer; it is in the system's privacy settings. |
| `permissions.preview-ready` | What a program in the sandbox serves is shown beside the chat, in a frame that cannot reach the app. |
| `permissions.preview-elsewhere` | What a program serves is opened in your own browser. |
| `permissions.marks-ask` | Asks you, as shipped |
| `permissions.marks-open` | Free, as shipped |
| `waiting.title` | A change to {name} ({kind}) waits |
| `waiting.about` | Keep it, and it shows from now on. Drop it, and all stays as it is. |
| `waiting.keep` | Keep |
| `waiting.drop` | Drop |
| `waiting.gone-title` | Taking away {name} ({kind}) waits |
| `waiting.gone-about` | Take it away, and it is gone for good. Leave it, and all stays as it is. |
| `waiting.gone-keep` | Take away |
| `waiting.gone-drop` | Leave it |
| `waiting.page` | page |
| `waiting.component` | component |
| `waiting.object` | object |
| `waiting.pet` | pet |
| `models.ready` | Ready |
| `models.loading` | Being read into memory… |
| `models.loaded` | In memory; it is let go after two minutes with nothing to do |
| `models.set-up` | Set up; whether it answers is seen when it is asked |
| `models.not-fetched` | Not on this device: {bytes} to fetch |
| `models.halted` | {have} of {bytes} is here; it goes on from there |
| `models.fetching` | Fetching: {have} of {bytes} |
| `models.listen` | Hearing |
| `models.speak` | Speaking |
| `models.think` | Thinking |
| `models.about-listen` | Turns what you say into words. The wake word is always heard by this device itself. |
| `models.about-speak` | Reads replies aloud. |
| `models.about-think` | Answers in the chat, and does the work of the agents that have no model of their own. |
| `models.of-system` | of this device |
| `models.of-here` | in this app |
| `models.of-server` | a server |
| `models.of-command` | a program |
| `models.use` | Use |
| `models.used` | In use |
| `models.fetch` | Fetch {bytes} |
| `models.go-on` | Go on |
| `models.stop` | Stop |
| `models.remove` | Remove |
| `models.yes` | Fetch it |
| `models.no` | Not now |
| `models.ask` | {bytes} from {hosts}, under {licences}. The files are kept in this app’s own folder, checked against their SHA-256, and can be removed here. That site sees your address and what is fetched. Working, it takes up to {memory}. |
| `models.goes-to` | What you give it goes to {server} |
| `models.languages` | Languages: {languages} |
| `models.less` | Less |
| `models.more` | More |
| `models.default` | as it comes |
| `models.own` | the language’s own |
| `models.on` | On |
| `models.off` | Off |
| `models.about` | Who thinks, hears and speaks for you: one of each for the whole app. |
| `models.add` | Add a model |
| `models.close` | Close |
| `models.back` | Back |
| `models.settings` | Settings |
| `models.type-key` | Type the key |
| `models.wants-key` | its key is needed |
| `models.here` | on this computer |
| `models.on-this-device` | on this device |
| `models.at` | at {server} |
| `models.by-program` | by a program signed in as you |
| `models.none` | No model |
| `models.chip` | Who thinks: {model}. Pick another |
| `models.chip-gone` | {model} is gone |
| `models.for-all` | Thinks for every agent |
| `models.only-for` | Only for {agent} |
| `models.the-apps-again` | Use the app's again |
| `models.all` | All models and their settings |
| `models.reads` | Reads about {words} words at once. |
| `models.short-tasks` | Good for short tasks. |
| `models.said-by-you` | Set by you. |
| `models.said-by-server` | Said by the server. |
| `models.said-by-file` | From its file. |
| `models.said-by-nobody` | Not told: this is a guess. If you know it, set it. |
| `models.needs-one` | It needs a model to think with, and none is here yet. |
| `models.nobody-now` | Nobody thinks now. |
| `models.wants-yes` | Waits for your yes |
| `models.only-steps` | it is for one short step at a time, and loses its way as an agent: use another |
| `models.only-runs` | it is a line for a shell, which answers an instance of an engine, not the chat |
| `models.only-on-a-computer` | it is a program: it runs on a computer, not in a web page or on a phone |
| `models.only-its-api` | the chat asks a server by the chat or the messages API, and this file names another: it is only for an instance's runs |
| `models.say-yes` | Say yes to it |
| `models.gone` | {model}, which thought until now, is gone. Nothing is asked until you use another. |
| `models.cannot-now` | {model} cannot be asked in the chat now. Use another, or add one. |
| `models.use-named` | Use {name} |
| `models.use-as` | Use it by {kind} |
| `models.use-another` | Use another |
| `models.key-again` | {model} needs its key again. It goes to {server} only. |
| `models.its-key` | Its key |
| `models.its-name` | The model's name, as its server has it |
| `models.nameless` | Type the model's name: the server's list does not have it, or there is no list. |
| `models.not-in-list` | Another one, not in this list |
| `models.work-is-there` | Work on {server} uses the models of that computer. Here, this needs one of its own. |
| `models.asked-first` | It is asked one short question first, to see that it answers. |
| `models.on-this-computer` | Found on this computer |
| `models.programs-here` | Programs on this computer. They are signed in as you: what you send goes to their maker, and each answer counts on your account. |
| `models.found-there` | Found on {computer}, the computer this page is paired with |
| `models.programs-there` | Programs on {computer}. They run there, signed in as you: what you send goes to their maker, and each answer counts on your account. |
| `models.not-there` | Not on {computer} |
| `models.signed-in` | Signed in |
| `models.not-signed-in` | Not signed in: sign in there, in the program itself |
| `models.only-watches` | This browser only watches {computer}. It sees these, and cannot add them: pair it again with the link of dry pair --control. |
| `models.ask-there` | Use {name} on {computer}? |
| `models.runs-there` | It runs on {computer}, not in this browser, each time a model is asked here. Your yes is kept there, for this very line. |
| `models.pair-first` | {model} thinks on a computer that does not know this browser any more. Pair it again, or use another model. |
| `models.all-yours` | Every model that runs on this computer is yours already. |
| `models.looking` | Looking on this computer… |
| `models.more-from` | More from {server} |
| `models.and-more` | And {count} more: write a part of the name. |
| `models.look-here` | Look on this computer |
| `models.look-again` | Look again |
| `models.type-address` | Type an address |
| `models.other-program` | Another program |
| `models.no-program` | {program}: there is no such program on this computer. |
| `models.its-line` | The program and its arguments, as you would type them |
| `models.about-line` | It gets the prompt on its input, and what it writes is the answer. No shell reads the line. |
| `models.fm` | This Mac's own model (fm) |
| `models.about-fm` | Comes with this Mac. Nothing leaves it. It is small: good for short steps, and it can lose its way in longer work. |
| `models.about-program` | A program signed in as you. What you send goes to its maker, and each answer counts on your account. |
| `models.ask-program` | Use {name}? |
| `models.left-claude` | Its own tools are turned off. What your organisation set for it still holds. |
| `models.left-codex` | It cannot change your files, but it can still read those you can read, and send what it read to its maker. |
| `models.left-copilot` | It may write no file and run no command. Servers of tools you set up for it stay there, but what would ask you is refused. |
| `models.left-own` | It runs as you, and may do whatever that program may do. |
| `models.thinks-now` | {model} thinks now. |
| `models.back-to` | Back to {model} |
| `models.one-quest-at-work` | One mission is at work. |
| `models.quests-at-work` | {count} missions are at work. |
| `models.one-quest-goes-along` | The mission at work goes on with it too |
| `models.quests-go-along` | {count} missions at work go on with it too |
| `models.swap-elsewhere` | With {model}, what they read is sent away from this computer. Shall they go on with it? |
| `models.swap-smaller` | {model} reads less than half as much at once, so they may forget more. Shall they go on with it? |
| `models.swap-not-now` | {model} cannot be asked before its key is typed. Shall they wait for it? |
| `models.swap-all` | Use it for them too |
| `models.swap-keep` | Use it, but not for them |
| `models.one-quest-keeps` | One mission goes on with it; it will take the one that thinks then. |
| `models.quests-keep` | {count} missions go on with it; they will take the one that thinks then. |
| `models.one-run-elsewhere` | One run goes on with the model it began with. |
| `models.runs-elsewhere` | {count} runs go on with the models they began with. |
| `models.move-runs` | Use this one for them |
| `models.ask-remove` | Remove {model}? Its file, its settings and its key go for good. |
| `models.nobody-then` | It thinks now: nobody does until you use another. |
| `models.also-set` | These agents are set to it, and will ask the app's: {agents}. |
| `models.set-temperature` | Temperature |
| `models.about-temperature` | 0 gives nearly the same answer each time, higher more surprising ones; left alone, the server's own |
| `models.set-longest-answer` | Longest answer |
| `models.about-longest-answer` | Where an answer is cut off |
| `models.set-holds` | How much it holds |
| `models.about-holds` | What it reads and what it answers, together. Left empty, it is as its server says |
| `models.set-reasoning` | Reasoning |
| `models.about-reasoning` | How long it thinks before it answers, where the model can; with none it is not told |
| `models.set-calls` | How it calls a tool |
| `models.about-calls` | With words, it reads of its tools and writes its calls: this did better when both were tried. With tools, its server is given them, if it takes any |
| `models.set-at-once` | Answers at once |
| `models.about-at-once` | How many requests its server is sent at the same time; the rest wait in line, your words first. Left alone, 1 on this computer and 4 elsewhere |
| `models.set-quests` | The super agent may use it |
| `models.about-quests` | It may pick this model for a piece of work; what the work needs is sent there then |
| `models.device` | This device |
| `models.about-device` | What this device brings: its own recogniser and its own voices, or the browser's. |
| `models.about-kokoro` | Reads aloud, in English and Spanish. |
| `models.about-whisper` | Hears about a hundred languages, English and Spanish among them. It can write words nobody said when it hears silence. |
| `models.set-away` | Sound may leave this device |
| `models.about-away` | Some browsers send what you say to their maker to turn it into words; the chat asks you before the first time |
| `models.set-voice` | Voice |
| `models.about-voice` | Who reads replies aloud, of the voices on this device |
| `models.about-voice-each` | Who reads replies aloud; each knows one language |
| `models.set-speed` | Speed |
| `models.about-speed` | 1 is the voice's own |
| `models.about-speed-pitch` | 1 is the voice's own; the pitch stays |
| `models.set-pause` | Pause |
| `models.about-pause` | How long you are quiet before what you said is turned into words |
| `models.set-loudness` | Counts as speech |
| `models.about-loudness` | How loud you are at least; what is quieter is never listened to |
| `models.times` | times |
| `models.seconds` | seconds |
| `parts.about` | What this app is made of and what it keeps, by kind. Open a kind to see its things. |
| `parts.all` | All kinds |
| `parts.shipped` | As shipped |
| `parts.yours` | Yours |
| `parts.changed` | Changed by you |
| `parts.count` | {count} of yours |
| `parts.broken` | It cannot be read: {why} |
| `parts.new` | A new one |
| `parts.new-about` | It begins as an example. Change it, give it a name and save it. |
| `parts.copy-only` | The one that came with the app stays as it is. Save yours under another name |
| `parts.only-read` | It is only read here |
| `parts.save` | Save |
| `parts.needs-a-name` | Give it a name. |
| `parts.taken` | {name} is there already. Open that one to change it, or write another name. |
| `parts.waits` | A change waits |
| `parts.waits-gone` | It is to be taken away |
| `parts.keep` | Keep it |
| `parts.drop` | Drop it |
| `parts.values` | Its values |
| `parts.values-about` | Each is kept at once; Enter sets it. Empty a box to take the value away. |
| `parts.copy` | Copy its text |
| `parts.put-back` | Put back |
| `parts.put-back-about` | What you changed in {name} goes, and the one that came with the app is used again. |
| `parts.delete` | Delete |
| `parts.delete-about` | {name} goes for good. |
| `parts.delete-shipped-about` | {name} goes. It came with the app: you can put it back here whenever you like. |
| `parts.goes-too` | Its chat and its memory go with it. |
| `parts.goes-too-team` | Its chat and its memory go with it, and those it made for its team: {names}. |
| `parts.gone` | Taken away by you |
| `parts.gone-about` | It came with the app, and you took it away. Put it back as it came, or change it first. |
| `parts.used` | It cannot be deleted now |
| `parts.nothing-set` | Nothing is set here |
| `kinds.page` | Pages |
| `kinds.about-page` | What stands where on a page of this app. |
| `kinds.component` | Components |
| `kinds.about-component` | How one record looks on a page. |
| `kinds.object` | Objects |
| `kinds.about-object` | What a record holds. |
| `kinds.element` | Elements |
| `kinds.about-element` | What the app itself draws, and pages are made of. |
| `kinds.pet` | Pets |
| `kinds.about-pet` | What lives beside the page. |
| `kinds.theme` | Themes |
| `kinds.about-theme` | Colours, sizes and pictures. |
| `kinds.key` | Keys |
| `kinds.about-key` | What each key does. |
| `kinds.prompt` | Prompt |
| `kinds.about-prompt` | What the terminal of the app’s own Linux machine writes before a command. |
| `kinds.word` | Words |
| `kinds.about-word` | What the app says, in each language. Yours has only the lines you change. |
| `kinds.model` | Models |
| `kinds.about-model` | Where a model is reached, and how. |
| `kinds.preference` | Preferences |
| `kinds.about-preference` | What you chose, one by one. |
| `kinds.agent` | Agents |
| `kinds.about-agent` | Who you chat with: its tools, its skills and how it works. |
| `kinds.role` | Roles |
| `kinds.about-role` | Who the super agent gives work to. |
| `kinds.skill` | Skills |
| `kinds.about-skill` | What an agent reads when it needs it. |
| `kinds.artifact` | Artifacts |
| `kinds.about-artifact` | Tools, skills and a text that belong together. |
| `kinds.response` | Responses |
| `kinds.about-response` | The parts of a model’s answer. |
| `kinds.cycle` | Cycles |
| `kinds.about-cycle` | The numbers and sentences by which work goes round. |
| `kinds.tool` | Tools |
| `kinds.about-tool` | A program or a server of your own that an agent may use, or that says something on the dashboard. |
| `kinds.engine` | Engines |
| `kinds.about-engine` | What an instance runs, beside the chat. |
| `kinds.list` | Lists |
| `kinds.about-list` | Records of one sort on a page of their own, with a form to add one. |
| `kinds.record` | Records |
| `kinds.about-record` | What the objects hold, such as your projects. |
| `pages.dashboard` | Dashboard |
| `pages.home` | Home |
| `pages.chat` | Chat |
| `pages.super-agent` | Super agent |
| `pages.agents` | Agents |
| `pages.instance` | Instance |
| `pages.server` | Server |
| `pages.workspace` | Workspace |
| `pages.gallery` | Gallery |
| `pages.settings` | Settings |
| `pages.keys` | Keys |
| `pages.models` | Models |
| `pages.pairing` | Pairing |
| `pages.permissions` | Permissions |
| `pages.every-part` | Every part |
| `pages.state` | State |
| `dashboard.runs` | Runs |
| `dashboard.about-runs` | How each stands, and what it took |
| `dashboard.no-runs` | No run yet |
| `dashboard.start-run` | Start one on the page Home with its first words. |
| `dashboard.needs-you` | Needs you |
| `dashboard.nothing-needs-you` | Nothing that runs needs you |
| `dashboard.no-sessions` | No Linux machine runs |
| `dashboard.open-server` | Open the server |
| `dashboard.this-app` | This app |
| `dashboard.projects` | Projects |
| `dashboard.about-projects` | What you are building, in one place |
| `dashboard.no-projects` | No projects yet |
| `dashboard.add-below` | Add the first one below. |
| `dashboard.add-project` | Add a project |
| `dashboard.add` | Add |
| `home.about` | Start a run with its first words, and follow it here. |
| `home.its-runs` | Its runs |
| `home.engine-unread` | Its file cannot be read: |
| `home.about-runs` | Newest first; a press opens one here |
| `home.no-run` | No run yet |
| `home.type-above` | Type its first words above. |
| `home.changed` | What it changed |
| `home.about-changed` | With its own tools. Files changed by commands it ran in the terminal are not listed. |
| `home.nothing-changed` | Nothing was changed yet |
| `home.none-open` | No run is open |
| `home.open-one` | Start one with its first words, or press one of its runs. |
| `home.artifacts` | Its artifacts |
| `home.about-artifacts` | Texts it keeps in front of itself, such as its plan. Its model is shown each of them at every step, as it is then. |
| `home.no-artifact` | No artifact yet |
| `home.more` | More: another engine, a folder of yours |
| `instance.none-open` | No instance is open |
| `instance.open-one` | Open one from its tile on the home page. |
| `instance.back` | Back to its engine |
| `server.about` | Linux machines that run inside this app, and their terminals. |
| `server.none-open` | No instance is open |
| `server.open-one` | Make one, or open one from the list. |
| `server.no-kinds` | No other instance can be made on this device. |
| `server.instances` | Instances |
| `server.no-instances` | None yet |
| `settings.kept-at-once` | A change shows at once, and is kept |
| `settings.look` | Look |
| `settings.theme` | Theme |
| `settings.about-theme` | Its colours, sizes and picture |
| `settings.variation` | Variation |
| `settings.about-variation` | Light, dark, or one of the theme's own |
| `settings.font` | Font |
| `settings.about-font` | What the app's words are drawn in: the theme's, or one of yours |
| `settings.language` | Language |
| `settings.about-language` | What the app and its pages speak |
| `settings.opens` | First page |
| `settings.about-opens` | The page the app opens on at every start |
| `settings.wallpaper` | Wallpaper |
| `settings.company` | Company |
| `settings.pet` | Pet |
| `settings.about-pet` | The cat walks behind the page; the journey has its own lane |
| `settings.reactions` | Reactions |
| `settings.about-reactions` | To all that happens in the app, to few things (the agent waits, answered or failed), or to none |
| `settings.low-power` | Low power |
| `settings.about-low-power` | Fewer pictures of the pet, and no motion; the pet still answers. On, off, or as the system says |
| `settings.voice` | Voice |
| `settings.spoken-language` | Spoken language |
| `settings.about-spoken-language` | What you dictate in, and what replies are read in |
| `settings.wake-word` | Wake word |
| `settings.about-wake-word` | What you say before a command, while the chat always listens; Enter sets it |
| `settings.silence` | Silence |
| `settings.about-silence` | How many seconds of it send a command; Enter sets it |
| `settings.mending` | Mending |
| `settings.about-mending` | The chat's model is given what you dictate, before you send it, to mend misheard words and punctuation; Undo takes it back |
| `settings.own-themes` | Themes of your own |
| `settings.new-theme` | A new theme |
| `settings.name` | Name |
| `settings.make` | Make |
| `settings.values` | Values |
| `settings.about-values` | Each is the theme's until you change it; yours stays on top of any theme. Empty a box to give it back. |
| `settings.permissions` | Permissions |
| `settings.about-permissions` | What this app may do here and who decides it, where agents work, and what they may call |
| `settings.open-permissions` | Open the permissions |
| `settings.models` | Models |
| `settings.about-models` | Who thinks, hears and speaks, and where another is added |
| `settings.open-models` | Open the models |
| `settings.pairing` | Pairing |
| `settings.about-pairing` | Use this app from a phone, or another computer from here |
| `settings.open-pairing` | Open pairing |
| `settings.keys` | Keys |
| `settings.about-keys` | Which keys do what, and which file says so |
| `settings.open-keys` | Open the keys |
| `settings.state` | State |
| `settings.about-state` | Every document and file the app keeps, by name |
| `settings.open-state` | Open the state |
| `settings.every-part` | Every part |
| `settings.about-every-part` | All this app is made of and keeps, by kind: read one, change it, put it back, copy it |
| `settings.open-every-part` | Open every part |
| `settings-keys.how` | To change one, open Every part, then Keys. A line there is a key and what it calls: “cmd-j: open-next-waiting” gives cmd-j that, and “cmd-j: nothing” takes it away. |
| `settings-keys.none` | No key is bound |
| `settings-keys.about-none` | Every key was taken away, or your keys are empty. |
| `settings-keys.palette` | Palette |
| `settings-keys.about-palette` | Everything the app does with one press, to search |
| `settings-keys.search` | Search and run |
| `settings-pairing.sessions-there` | Sessions on the server |
| `settings-pairing.pair-first` | Pair with a server first, then ask it for its sessions. They run there, and show here once attached. |
| `settings-pairing.none-listed` | None listed |
| `settings-pairing.about-none-listed` | The server's sessions are listed here once it was asked. |
| `settings-pairing.shell-there` | + shell there |
| `settings-permissions.only-looks` | Looking at this page asks you nothing. An agent may read it, and change nothing on it. |
| `settings-permissions.agents-may-call` | What agents may call |
| `settings-permissions.about-tools` | You may close any of these to agents, have it ask you, or let one that asks run freely. Pairing, keys, models, the answers to an agent's questions and this page stay yours alone. |
| `settings-permissions.still-ask` | Whatever you pick, these still ask: a program on this computer, work in a folder of yours, and a file with a button for something that asks. |
| `settings-permissions.each-tool` | Each kind of thing, and each tool |
| `settings-state.about` | Every document and file the app keeps, by the name it is kept under |
| `settings-state.nothing` | Nothing is kept yet |
| `agents-work-card.place` | Agents work in |
| `agents-work-card.about-place` | The sandbox, a Linux machine that reaches nothing of yours, or this computer. An agent's own page may say otherwise for it |
| `agents-work-card.asks` | Ask before a command |
| `agents-work-card.about-asks` | On this computer a command can do all that you can. With never, an agent may delete, send or install anything of yours and you see it only afterwards |
| `agents-work-card.home` | Folder on this computer |
| `agents-work-card.about-home` | Each agent has one of its own in it, and its file tools stay there; Enter sets it |
| `agents-work-card.may-ask` | Agents may ask for this computer |
| `agents-work-card.about-may-ask` | One that works in the sandbox may then ask you for a folder here, and you say yes or no each time. Off, it is told that it may not |
| `app-card.title` | The app |
| `app-card.theme` | Theme |
| `app-card.variation` | Variation |
| `app-card.font` | Font |
| `app-card.pet` | Pet |
| `app-card.projects` | Projects |
| `connect-card.link` | Link |
| `connect-card.connect` | Connect |
| `connect-card.address` | Address |
| `connect-card.look` | Look |
| `connection-card.title` | Connection |
| `far-session.attach` | Attach |
| `instance-panel.message` | Message |
| `instance-panel.send` | Send |
| `looked-card.title` | Check the words |
| `looked-card.code` | Code |
| `looked-card.pair` | The words match: pair |
| `model-choice.title` | Its model |
| `model-choice.when` | Changes from its next step on |
| `model-choice.again` | Pick the same one again after you change its file. |
| `model-choice.model` | Model |
| `model-choice.ask` | Ask this one |
| `newest-picture-card.title` | Its newest picture |
| `new-instance-card.title` | Start an instance |
| `new-instance-card.folder` | Folder |
| `new-instance-card.new` | + New instance |
| `own-run-form.title` | A new run |
| `own-run-form.words` | Words |
| `own-run-form.folder` | Folder |
| `own-run-form.mode` | How it asks |
| `own-run-form.its-model` | Its model |
| `own-run-form.start` | Start the run |
| `own-run-form.about-mode` | The words for how it asks are the program's own. The first asks you before anything it was not allowed yet; its question comes to you here, as it asks it. |
| `new-run-form.title` | A new run |
| `new-run-form.words` | Words |
| `new-run-form.start` | Start the run |
| `pane-mark.name` | Pane {name} |
| `part-form.name` | Name |
| `part-form.text` | Text |
| `build-card.model` | Model |
| `build-card.time` | Time at work |
| `build-card.answers` | Answers of the model |
| `build-card.calls` | Tool calls |
| `build-card.failed` | Failed calls |
| `build-card.read` | Tokens read |
| `build-card.wrote` | Tokens written |
| `project-card.title` | Title |
| `project-card.about` | About |
| `project-card.uses` | Uses |
| `project-card.edit` | Edit |
| `project-card.remove` | Remove |
| `own-tool-card.look` | Look now |
| `own-tool-card.at` | Looked at {time} |
| `own-tool-card.not-known` | Not known |
| `own-tool-card.runs` | It runs: {command} |
| `own-tool-card.failed` | It did not work: {why} |
| `question-card.no` | No |
| `remote-card.title` | Remote control |
| `remote-code-card.title` | Scan with your phone |
| `remote-code-card.close` | Close |
| `remote-phone-card.ask-revoke` | Revoke {name}? |
| `remote-phone-card.revoke` | Revoke |
| `server-card.title` | Server |
| `session-kind.new` | New {name} |
| `session-line.ask-remove` | Remove {name}? |
| `session-line.remove` | Remove |
| `session-place.start` | Start |
| `lists.new` | A new one |
| `lists.add` | Add |
| `lists.edit` | Edit |
| `lists.remove` | Remove |
| `lists.empty` | Nothing here yet |
| `hints.part-name` | a-name-for-it |
| `hints.message` | What it should do next |
| `hints.new-run` | What it should do |
| `hints.its-model` | The one it is set to |
| `hints.project-title` | What it is called |
| `hints.project-about` | What it is |
| `hints.theme-name` | Its name |
| `hints.speed` | 1 is the voice's own; 0.5 to 2 |
| `hints.wake-word` | 4 letters or more |
| `hints.silence` | Seconds, 0.5 to 10 |
| `running.heading` | At work |
| `running.ready-as` | Ready: {model} |
| `running.no-model` | No model yet |
| `running.needs-key` | {model} needs its key |
| `running.needs-yes` | {model} waits for your yes |
| `running.chat` | Chat |
| `running.asks` | asks you: may it run {what}? |
| `running.one-needs-you` | 1 needs you |
| `running.need-you` | {count} need you |
| `running.rang` | Rang the bell: it may wait for you |
| `running.nothing-needs-you` | Nothing needs you now. |
| `running.ended` | {count} ended |
| `running.at-rest` | {count} at rest |
| `running.on` | On {name} |
| `sessions.starting` | Starting |
| `sessions.running` | Running |
| `sessions.ended` | Ended |
| `sessions.ended-with` | Ended with exit code {code} |
| `sessions.ended-by-a-signal` | Ended by a signal |
| `sessions.stopped` | Stopped by you |
| `sessions.failed` | Could not start: {why} |
| `sessions.closed` | Ended when the app was closed |
| `sessions.machine-starting` | Starting its Linux machine |
| `sessions.page-closed` | Ended with the page: a reload ends its Linux machine. Started again, it gets a new one, on the disk it had |
| `sessions.here` | On this computer |
| `sessions.in-this-page` | In this page |
| `sessions.in-a-machine` | In a Linux machine |
| `sessions.elsewhere` | On another dry |
| `sessions.page-shell` | a Linux shell inside this page |
| `sessions.login-shell` | your login shell |
| `sessions.kind-gone` | {kind}, a kind this app no longer has |
| `sessions.about` | {runs}, in {folder} |
| `sessions.open` | Open |
| `sessions.stop` | Stop |
| `sessions.use-here` | Use it here |
| `sessions.again` | Start again |
| `sessions.its-machine` | Its Linux machine: {uses} |
| `sessions.machine-of-session` | The Linux machine of the session {name} |
| `sessions.machine-of-instance` | The Linux machine of the instance {name} |
| `sessions.memory` | {used} MB in use, of at most {limit} MB |
| `sessions.memory-used` | {used} MB in use |
| `sessions.memory-limit` | At most {limit} MB; how much is in use is not known yet |
| `sessions.memory-unknown` | How much it uses is not known yet |
| `sessions.disk` | {kept} MB kept on its disk |
| `sessions.no-network` | No network |
| `sessions.may-fetch` | May fetch from the hosts on your list |
| `sessions.fetched` | {down} fetched, {up} sent |
| `sessions.refused` | refused: {hosts} |
| `sessions.there` | {id} on {name} |
| `sessions.about-there` | {runs}, in {folder} there |
| `sessions.attach-again` | Attach again |
| `sessions.attaching` | Attaching |
| `sessions.not-attached` | Not attached: {why} |
| `sessions.connecting` | Connecting to {name} |
| `sessions.reconnecting` | Reconnecting to {name}: {why} |
| `sessions.not-taken` | Running. Not taken by {name}: {why}. |
| `sessions.runs-on` | Running. |
| `sessions.byte-unsent` | 1 byte typed here was not sent. |
| `sessions.bytes-unsent` | {count} bytes typed here were not sent. |
| `instances.seconds` | {seconds} s |
| `instances.minutes` | {minutes} min {seconds} s |
| `instances.ready` | Ready for its first words |
| `instances.done` | Done; say more to go on |
| `instances.thinking` | Asking the model |
| `instances.working` | Running {tool} |
| `instances.asks` | Waiting for your yes or no |
| `instances.asks-to` | Waiting for your yes or no to {tool} |
| `instances.stopped` | Stopped |
| `instances.failed` | Failed: {why} |
| `instances.stop` | Stop |
| `instances.retry` | Try again |
| `instances.shorten` | Shorten the run |
| `instances.terminal` | Open in a terminal |
| `instances.nothing-yet` | Nothing has happened yet: tell it what to do, in the box below. |
| `instances.phase` | Phase: {phase} |
| `instances.model-there` | The model it asks is picked on {name}. |
| `instances.model-chat` | Asks the server connected on the chat's page. |
| `instances.model-here` | Asks the model in {file}. |
| `instances.changed-there` | What it changed is shown only on {name}, in the app's own window there. |
| `instances.changed-unknown` | What it changed cannot be shown: {why} |
| `instances.artifacts-there` | What it keeps in front of itself has not come from {name} yet. |
| `instances.artifacts-unknown` | Its artifacts cannot be shown: {why} |
| `instances.artifact-text` | Kept as written, in {file}. |
| `instances.artifact-live` | Live: {about}, looked at again each time the model is asked. |
| `instances.new-file` | new file |
| `instances.removed` | removed |
| `instances.edited` | changed |
| `instances.lines-hidden` | {title}. Its lines are not shown: {why} |
| `instances.lines-same` | no lines changed |
| `instances.lines-added` | {count} lines added |
| `instances.one-line-added` | 1 line added |
| `instances.lines-removed` | {count} lines removed |
| `instances.one-line-removed` | 1 line removed |
| `instances.lines-both` | {count} lines added, {removed} removed |
| `instances.one-line-both` | 1 line added, {removed} removed |
| `instances.used` | Read {read} tokens, wrote {wrote} |
| `instances.full` | Read {read} tokens, wrote {wrote}; {full}% of what the model holds |
| `instances.comma` | , |
| `instances.you` | You |
| `instances.shortened` | The run was shortened; the model goes on from its notes |
| `instances.model` | The model |
| `instances.model-thinks` | The model is thinking |
| `instances.step-failed` | {call} (failed) |
| `instances.allowed-from` | {call}; allowed from {name} ({id}) |
| `instances.told-no-from` | {call}; told no from {name} ({id}) |
| `instances.question` | May it {do} on {place}? |
| `instances.run` | run {tool} |
| `instances.see` | see {kind} |
| `instances.change` | change {kind} |
| `instances.remove` | remove {kind} |
| `instances.this-machine` | this machine |
| `instances.yes` | Yes, run it |
| `instances.yes-there` | Yes, run it there |
| `instances.in-your-folder` | Works in your folder {folder}. {sealed} |
| `instances.in-its-folder` | Works in the folder {folder}, {place}. {sealed} |
| `instances.in-a-folder-there` | Works in the folder {folder}, on {name}. {sealed} |
| `instances.lacks` | {folder} Has no {tools} here: it is told so if it asks for one. |
| `instances.lacks-there` | {folder} Has no {tools} there: it is told so if it asks for one. |
| `instances.with-its-own` | A program with tools of its own does the work, with your settings and your sign-in: it can do on {place} what you can do in a terminal, and it asks you only what its own settings make it ask. |
| `instances.sealed-there` | Its steps are decided inside a sealed file; what it reads, writes and runs is done by {name}'s app on that machine, commands only after a yes. |
| `instances.sealed-here` | Its steps are decided inside a sealed file; what it reads, writes and runs is done by this app on this machine, commands only after a yes. |
| `instances.sealed-page` | Its steps are decided inside a sealed file; what it reads and writes is done by this page, and what it runs, runs in a Linux machine of its own inside the page, which reaches nothing outside itself, so nobody is asked. |
| `instances.sealed-elsewhere` | Its steps are decided inside a sealed file; what it reads, writes and runs is done by another dry on its own machine, commands only after a yes there. |
| `instances.more-in-run` | … {count} more lines in the run |
| `instances.more-in-file` | … {count} more lines in {file} |
| `instances.more-hidden` | … {count} more lines not shown here |
| `tiles.no-model` | No model is kept, so a run has nothing to ask. Add one on the page Models, then start the run again. |
| `tiles.no-words` | Say what the run should do first. |
| `tiles.says` | {doing} · {place} |
| `tiles.one-needs-you` | 1 needs you |
| `tiles.need-you` | {count} need you |
| `tiles.working` | {count} working |
| `tiles.waiting` | {count} waiting |
| `tiles.failed` | {count} failed |
| `tiles.ended` | {count} ended |
| `tiles.none-yet` | None yet |
| `tiles.nothing-kept` | Nothing is kept yet |
| `tiles.database` | A database: {size} in {count} things |
| `tiles.database-one` | A database: {size} in 1 thing |
| `tiles.files` | Files: {size} in {count} things |
| `tiles.files-one` | Files: {size} in 1 thing |
| `tiles.off` | Off |
| `tiles.on` | On |
| `tiles.on-at` | On at {address} |
| `tiles.could-not-start` | Could not start |
| `tiles.could-not-start-why` | Could not start: {why} |
| `tiles.starting` | Starting |
| `tiles.memory` | {used} of {limit} MB in use |
| `tiles.memory-used` | {used} MB in use |
| `tiles.memory-limit` | Not known yet, of {limit} MB |
| `tiles.memory-unknown` | Not known yet |
| `tiles.need` | need you |
| `tiles.need-one` | needs you |
| `tiles.run` | run |
| `tiles.run-one` | runs |
| `tiles.no-machines` | Linux machines in use |
| `tiles.machine-unknown` | Linux machine; its memory is not known yet |
| `tiles.machines-unknown` | Linux machines; their memory is not known yet |
| `tiles.of-one` | of {limit} MB, in 1 Linux machine |
| `tiles.of-many` | of {limit} MB, in {count} Linux machines |
| `tiles.runs-ended` | Stopped; each is on the home page |
| `tiles.sessions-ended` | Start one again, or take it away |
| `tiles.this-server` | This app as a server |
| `tiles.asked-by-new` | A new run asks it, unless its engine names another |
| `tiles.asked-by-none` | Kept; no run asks it now |
| `tiles.asked-by` | In use: {names} asks it |
| `tiles.theme` | Theme |
| `tiles.font` | Font |
| `tiles.pet` | Pet |
| `tiles.state` | State |
| `tiles.in-use` | {count} in use |
| `tiles.none-in-use` | None in use |
| `tiles.paired` | {server}, {count} paired |
| `tiles.none-paired` | {server}, none paired |
| `tiles.kept` | {count} kept |
| `tiles.none-kept` | None kept |
| `tiles.to-look-at` | {count} to look at |
| `tiles.none` | None |
| `tiles.no-starting` | The server this app is connected to does not let its clients start runs. |
| `tiles.new-run` | Say what a new {engine} should do: one press starts it and tells it. |
| `tiles.own-run` | {program} can do on {computer} what you can do in a terminal, with its own tools, your settings and your sign-in. The folder limits of dry do not hold it. |
| `tiles.own-line` | The line it is started with is {line} |
| `live.picture-at` | {name}, at {time} |
| `live.projects` | Projects |
| `live.about-projects` | on the go |
| `live.pages` | Pages |
| `live.about-pages` | to open |
| `live.themes` | Themes |
| `live.about-themes` | to wear |
| `live.pets` | Pets |
| `live.about-pets` | to pick from |
| `live.more` | and {count} more |
| `live.not-shown` | not shown |
| `live.not-used` | Could not be used |
| `live.the-server` | the server |
| `live.built-in` | built in |
| `live.from-theme` | theme |
| `live.yours` | yours |
| `palette.hint` | Search and run |
| `palette.nothing-matches` | Nothing matches |
| `palette.search` | Search |
| `palette.next-waiting` | Next that needs you |
| `palette.split-right` | Split right |
| `palette.split-down` | Split down |
| `palette.close-tab` | Close tab |
| `palette.next-tab` | Next tab |
| `palette.previous-tab` | Previous tab |
| `palette.next-pane` | Next pane |
| `palette.previous-pane` | Previous pane |
| `palette.move-tab` | Move tab to the next pane |
| `palette.grow` | Give this pane more room |
| `palette.shrink` | Give this pane less room |
| `palette.only` | Only this pane |
| `palette.new` | New {name} |
| `palette.reset` | Put {title} back as shipped |
| `palette.page` | page |
| `palette.instance` | instance |
| `palette.session` | session |
| `palette.task` | task |
| `palette.go` | go |
| `palette.workspace` | workspace |
| `palette.start-session` | start a session |
| `palette.start-instance` | start an instance |
| `palette.engine-unread` | its file cannot be read |
| `palette.open-instance` | the open instance |
| `palette.open-session` | the open session |
| `palette.variation` | variation |
| `palette.theme` | theme |
| `palette.key` | key |
| `workspace.nothing-open` | Nothing is open here |
| `workspace.about-nothing` | Open something from the list of what runs, find it in the command palette, or start a session here. |
| `workspace.no-artifact` | No artifact called {name} is kept now. |
| `workspace.not-inside` | The workspace is not shown inside one of its own panes. |
| `places.heading` | Where agents work |
| `places.sandbox` | A Linux machine that reaches nothing of yours, with Python and Bun |
| `places.computer` | This computer itself, at full speed, with everything you installed |
| `places.every-command` | Each command is shown whole and waits for your yes |
| `places.once-a-request` | Your first yes holds until the agent has answered |
| `places.never` | An agent deletes, sends or installs whatever it likes, with your rights, and you see it afterwards |
| `host.page-no-server` | A browser page cannot listen on the network, so it cannot be a server. |
| `host.phone-no-server` | A phone pauses the app when it leaves the screen, so it would drop its clients: on a phone, connect to a server instead. |
| `host.page-no-computer-here` | This page was not served by a computer of yours, so none works for it. On a computer, run dry serve and open its page in this browser. |
| `host.page-not-paired` | A computer of yours served this page, and does not know this browser yet. On the computer, run dry pair --control, and open the link it shows in this browser. |
| `host.phone-no-instance` | On a phone, instances run on a server: connect to one to start them. |
| `host.phone-no-terminal` | A terminal of the machine runs on a computer, and a phone lets an app start no program. |
| `host.windows-no-terminal` | A terminal of the machine runs on a computer, and the one for Windows is not built yet. |
| `host.page-sessions` | This browser has one instance: a Linux machine inside this page, which every agent works in. It reaches nothing outside itself but the package indexes of Python and npm: not your files, and not the network. |
| `host.mac-sessions` | An instance is a Linux machine of its own, and reaches nothing outside itself until you let it reach a network. The others run on this computer, as you, in your home folder. |
| `host.computer-sessions` | It runs on this computer, as you, in your home folder. |
| `host.no-machine` | No Linux machine runs on this device. |
| `host.page-no-network` | A browser page cannot reach package hosts itself: it opens no connection of its own, and the hosts do not answer a page from another site. So a Linux machine in a page has no network but the package indexes, which the page asks for it; in the Mac app the app carries it. |
| `host.page-no-computer` | A page in a browser starts no programs on your computer: here agents work in the sandbox. The app for a Mac can do both. |
| `host.phone-no-computer` | A phone lets an app start no program, so no agent works on it. |
| `host.other-no-computer` | Agents do not work on a computer with this system yet. |
| `host.no-looking` | This system's window cannot be read, so no picture is taken of it. |
| `host.page-no-folder` | A browser page cannot reach your folders, so each instance gets a new one of its own, in this page's storage. |
| `host.phone-no-folder` | On a phone no folder can be chosen: that is done on the computer the instances run on. |
| `host.page-state` | in this page's own storage |
| `host.app-state` | in the app's state folder |
| `pairing.off` | Off: no other device can reach this one. |
| `pairing.on` | On: devices on your home network reach it at {address}. |
| `pairing.failed` | It could not start: {why} Turn it off and on to try again. |
| `pairing.starting` | Starting. |
| `pairing.may-start` | Paired devices may start instances here, and steer them. |
| `pairing.only-steer` | Paired devices may steer the instances here, but not start new ones. |
| `pairing.may-answer` | They may answer an instance's questions too: a yes from a device runs the command on this machine. |
| `pairing.only-here-answers` | Only this machine answers an instance's questions. |
| `pairing.may-see` | They may see the sessions here: the list, and each terminal's screen as its program writes. |
| `pairing.may-not-see` | Paired devices do not see the sessions here. |
| `pairing.may-type` | They may type into the sessions here. That is a shell on this machine, as you, from every paired device: as powerful as SSH. |
| `pairing.only-here-types` | Only this machine types into the sessions here. Letting paired devices type gives each of them a shell on this machine, as you: as powerful as SSH. |
| `pairing.may-open` | They may open sessions here, of the kinds this app has, in your home folder. |
| `pairing.only-here-opens` | Only this machine opens sessions here. |
| `pairing.turn-on` | Turn on |
| `pairing.turn-off` | Turn off |
| `pairing.pair` | Pair a device |
| `pairing.let-start` | Let them start instances |
| `pairing.let-steer` | Let them only steer |
| `pairing.let-answer` | Let them answer questions |
| `pairing.answer-here` | Answer only here |
| `pairing.let-see` | Let them see sessions |
| `pairing.see-here` | Show sessions only here |
| `pairing.let-type` | Let them type, as you |
| `pairing.type-here` | Type only here |
| `pairing.let-open` | Let them open sessions |
| `pairing.open-here` | Open sessions only here |
| `pairing.no-code` | No code is open: it was used, it ran out, or too many wrong ones were tried. To pair a device, choose Pair a device again. |
| `pairing.pair-again` | Pair a device again |
| `pairing.about-code` | On the other device, open the link, or type the address {address} and then the code. Pair only if it shows these same words. |
| `pairing.code` | Code: {code} |
| `pairing.check` | Check words: {words} |
| `pairing.seen` | Paired {paired}; last seen {seen}. |
| `pairing.remote-may` | Your remote control: {may}. |
| `pairing.grant` | Given a grant: {may}. |
| `pairing.remote-no-grant` | Your remote control, with no grant: it may do what the switches for paired devices say. |
| `pairing.may-watch` | it may watch, and changes nothing |
| `pairing.may-control` | it may see and type, as you |
| `pairing.watch-only` | Watch only: it sees and changes nothing. |
| `pairing.remote-control` | Remote control: it types as you. A shell is as powerful as SSH: whoever holds the unlocked phone can run anything you can. |
| `pairing.certificate` | The phone's browser will warn once that it does not know this Mac: go on, that first time. After that, a warning means stop. |
| `pairing.new-watch` | New phone: watch only |
| `pairing.new-control` | New phone: remote control |
| `pairing.watch` | Watch only |
| `pairing.control` | Remote control |
| `pairing.listens` | This Mac now listens on your home network, port {port}, on every interface, until you switch the server off. |
| `pairing.will-listen` | Either button switches the server on: this Mac then listens on your home network, port {port}, on every interface, until you switch the server off. |
| `pairing.about-remote` | Scan a QR picture with your phone, and the phone is this Mac's remote control. One phone at a time. |
| `pairing.replaces` | A new phone replaces {name}: it stops working the moment the new one pairs. |
| `pairing.by-address` | Show the address instead |
| `pairing.waiting` | Waiting for the phone until {time}: the code works once. The phone that scans it is let in so that {may}. |
| `pairing.make-watch` | Make it watch only |
| `pairing.make-control` | Make it the remote control |
| `pairing.connecting-to` | Connecting to {address}. |
| `pairing.live` | Connected to {server} at {address}: the instances shown are its own. |
| `pairing.lost` | The connection to {address} was lost: {why} It is tried again by itself. |
| `pairing.removed` | {address} removed this device. Disconnect, then pair again to come back. |
| `pairing.disconnect` | Disconnect |
| `pairing.agents-here` | Agents at work on this machine, each in a folder of its own or one of yours. |
| `pairing.agents-gone` | {address} removed this device, so its agents are not shown here. |
| `pairing.agents-there` | Agents at work on {server}, each in a folder there. |
| `pairing.start-one` | Start one, open it, and tell it what to do. |
| `pairing.no-starting` | {server} lets this device steer its instances, not start them. |
| `pairing.folder-there` | It gets a new folder of its own: another can be chosen only on {server} itself. |
| `pairing.about-folder` | Left empty, it gets a new folder of its own. In a folder of yours, its file tools stay inside; a command it runs in the terminal can reach further, and asks you first. |
| `pairing.connect` | Connect to a server |
| `pairing.connect-another` | Connect to another server |
| `pairing.about-looked` | {name} at {address} shows these words. Give its code only if its own screen shows the same. |
| `pairing.a-while-ago` | a while ago |
| `pairing.soon` | soon |
| `pairing.connecting` | Connecting… |
| `pairing.looking` | Looking at the server… |
| `pairing.pairing` | Pairing… |
| `pairing.asking` | Asking the server… |
| `pairing.attaching` | Attaching… |
| `pairing.opening-there` | Opening it on the server… |
| `pairing.stopping-there` | Stopping it on the server… |
| `pairing.unreached` | Could not reach {name}: {why} Connect again to try once more. |
| `elements.pick-a-day` | Pick a day |
| `elements.choose` | Choose… |
| `elements.save` | Save |
| `elements.picture-broken` | This picture could not be read. |
| `elements.picture-on` | A picture on {host} |
| `elements.loading` | Loading… |
| `elements.load` | Load the picture |
| `phone.not-paired` | This page is not paired with {name} yet, so it has none of its models or agents. Paste the link or the code that dry pair shows there: |
| `phone.example` | https://…#pair=… or ABC-234 |
| `phone.no-code` | That is no code. It is the end of the link, or six letters and digits, as ABC-234. |
| `phone.pair` | Pair |
| `phone.not-now` | Not now |
| `phone.ask` | Get notices on this device when an agent or a mission on {name} needs you or is done? A notice shows its name and its last words, on a locked screen too. |
| `phone.turn-on` | Turn on |
| `phone.failed` | Notices could not be turned on: {why} |
| `phone.on` | Notices are sent to this device, also while this page is closed. |
| `phone.keep` | Keep them |
| `alerts.done` | {name} is done |
| `alerts.may-do` | May it {do}? Open it to read what, and to answer. |
| `alerts.may-run` | May it run a command? Open it to read which, and to answer. |
| `alerts.rests` | {name} rests |
| `alerts.goes-on` | Nobody works on it now. It goes on when you say so. |
| `alerts.waits` | It waits for a yes or no. |
| `alerts.asks` | {name} asks |
| `alerts.failed` | {name} failed |
| `picks.freely` | An agent does it without asking you |
| `picks.asks` | You are shown what it would do, each time |
| `picks.never` | No agent does it; you still can |
| `picks.power-system` | while the system is in its own low power mode, or, in a browser that tells, on a low battery |
| `picks.power-on` | always |
| `picks.power-off` | never |
| `picks.react-all` | to everything its file has a hook for |
| `picks.react-few` | only to what matters: the agent waits, answered or failed |
| `picks.react-none` | to nothing; it lives by itself |
| `picks.own-picture` | Choose a picture… |
| `picks.no-picture` | None |
| `took.read` | read {tokens} tokens |
| `took.cached` | {tokens} of them kept from before |
| `took.wrote` | wrote {tokens} |
| `took.full` | the model is {percent}% full |
| `took.plan` | {percent}% of the plan for {kind} used |
| `took.plan-reached` | the plan for {kind} is used up until {when} |
| `took.plan-reached-now` | the plan for {kind} is used up |
| `took.five-hours` | five hours |
| `took.week` | the week |
| `took.row-model` | Model |
| `took.row-read` | Tokens read |
| `took.row-cached` | Kept from the call before |
| `took.row-kept` | Kept for the next call |
| `took.row-wrote` | Tokens written |
| `took.row-first` | First word after |
| `took.row-all` | All of it after |
| `took.row-full` | How full the model is |
| `took.row-plan` | Plan for {kind} |
| `took.used-until` | {percent}% used, begins anew on {when} |
| `took.used` | {percent}% used |
| `took.not-known` | not known |
| `dates.days` | Monday, Tuesday, Wednesday, Thursday, Friday, Saturday, Sunday |
| `dates.months` | January, February, March, April, May, June, July, August, September, October, November, December |
| `dates.short-months` | Jan, Feb, Mar, Apr, May, Jun, Jul, Aug, Sep, Oct, Nov, Dec |
| `dates.today` | {weekday}, {day} {month} |
| `dates.moment` | {day} {month}, {time} |
| `keys.opens` | Open {name} |
| `keys.palette` | Open the palette |
| `keys.own` | the app's own |
| `keys.theme` | the theme {name} |
| `keys.yours` | yours |
| `values.light` | Light |
| `values.dark` | Dark |
| `values.all` | All |
| `values.few` | A few |
| `values.none` | None |
| `values.system` | As the system |
| `values.on` | On |
| `values.off` | Off |
| `values.freely` | Freely |
| `values.asks` | Asks |
| `values.never` | Never |
| `values.every-command` | Every command |
| `values.once-a-request` | Once a request |
| `values.sandbox` | Sandbox |
| `values.computer` | Computer |
| `values.by-the-language` | By the language |
| `values.by-the-theme` | By the theme |
| `values.dawn` | Dawn |
| `values.hills` | Hills |
| `values.aurora` | Aurora |
| `values.dots` | Dots |

## Elements (71)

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

### add-model

For a page that needs a model to think: while none can be asked it says why, and opens the same adding as the page Models, in place; for one whose key is not at hand, the box for it. While one can be asked there is nothing, but after another was picked here a line that says so, with the way back.

Holds: nothing

```markdown
- add-model
```

### agents

The agents there are (crates/chat), and all there is to say of one: a list of them with what each is for, and the open one's overview in sections of rows. A row has its name, a line that explains it and its value now; a press opens it in place to be changed. Who it is comes first: its description, its instructions and its memory. How it thinks, what it can use and how it works are behind one "more", opened too when something there needs the person. A change is written to the agent's file at once (`agents/{name}/agent.md`, in the chat's own files: `state/chat/` on a computer, the page's storage in a browser). A change the file cannot take is refused, with its reason by the row. At its foot: chat with it, duplicate it, delete it. It takes the height its column has left, as the chat does. The list's edge can be dragged (`agents-list` in `ui/panes.md`). Where the list and the overview do not fit side by side, the list is a row of names above.

Measures (px): `least-height` 420, `form` 720, `value` 260 · Holds: nothing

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

### amount

How much of something there is, in one line: its name, quieter words about it, the number at the end of the line, and a bar as long as its `share` of 100. With `within` it is a part of the one before it, stands further in and has no bar. One with no `share` has none either. As a `whole` the bar takes a line of its own under the words, from end to end.

| Key | Takes |
|---|---|
| `name` | text (on its own line) |
| `about` | text, optional |
| `number` | text, optional |
| `share` | text, optional |
| `within` | text, optional |

Looks: `part` (default), `whole` · Holds: nothing

```markdown
- amount: History
  - about: what it said before
  - number: 7,627
  - share: 100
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

### beside

A page, and beside it what is open on it. Each `pane` says which part of that it is: `page` is the page itself, and scrolls by itself; `head` and `foot` of what is open stay where they are, and its `body` scrolls between them. With nothing in the `head` nothing is open, and the page has all the room. The edge between the two is dragged (`quests-beside` in `ui/panes.md`). Where the two do not fit beside each other, as on a phone, what is open stands in the place of the page, with its `trail` over it: what of the page is still to be seen, and the way back. Where it is too low for a foot that stays, all of it scrolls as one. It takes the height its column has left.

Measures (px): `low` 440 · Holds: `pane` parts: its words, then elements inside

```markdown
- beside
  - pane: page
    - label: The page.
  - pane: head
    - label.name: What is open
  - pane: body
    - label: What it says.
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

A box with a title, around things that belong together. Its first look, glass, is the theme's: a theme's `components.md` may pick another. `asking` has the edge of what needs the person. Without a title, and with nothing left to hold, it is not there.

| Key | Takes |
|---|---|
| `title` | text, optional (on its own line) |

Looks: `glass` (default), `filled`, `outlined`, `plain`, `asking` · Holds: any elements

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

What changed in a text, line by line: `+` before a line added, `-` before one removed, each in the theme's colour for it. The other lines are there to show where; one that begins with `…` says how many are left out. `numbers` has for each line, on a line of its own, its number in the text before and in the text now, `12 14`, with a `.` for the one it is not in.

| Key | Takes |
|---|---|
| `lines` | text (on its own line) |
| `numbers` | text, optional |

Holds: nothing

```markdown
- changed-lines: + One line added
  - numbers: . 12
```

### chart

Numbers as bars, or as lines over time. Each row is a name, then its numbers, with ` | ` between them, as a table's; a name for each column stands on the element's own line. Words with no `|` there are the chart's title, over rows of one number each. A cell may have its unit, `4 mm` or `$1,200`, or be empty. The scale, the names and the colours are drawn from them.

| Key | Takes |
|---|---|
| `columns` | text (on its own line) |

Looks: `bars` (default), `lines` · Holds: `row` parts: its words

```markdown
- chart: Day | Rain | Wind
  - row: Monday | 4 mm | 12
  - row: Tuesday | 9 mm | 18
  - row: Wednesday | 0 mm | 7
```

### chat

A chat with one agent (crates/chat): its messages, each step of its work a line, and the box that says the next thing, whose button stops it while it works. Beside them, its work when it has phases or a folder: each phase, the checklist of the one it is in, and the files there, the open ones marked. An agent with a folder has a project: its files, each opened in an editor by a press; a live preview of the app it runs, when something in its instance answers on a port; a terminal in its folder; and what goes on there, to be suspended or stopped. The strip that picks another agent is there once there is one of the person's own, or another than the first was talked with; until then the page Agents leads to the others. Until something is said, one sentence says what this is, with three requests to begin with; until a model can be asked, the element `add-model` is there too. Beside the button that sends are three more. One dictates: the words appear in the box as they are said, those not finished yet in a quieter colour, under a waveform of the microphone, and the model mends them every few seconds and at the end, never a word the person changed; undo takes it back. One listens all the time for the wake word, and sends what is said after it. One reads replies aloud, with the speed and the voice beside it while it does. Each says why when this device cannot. On top stands who thinks for the agent shown (`model-chip`), to be changed there for all of them, or for one that has a model of its own for that one alone. The line under the box says how long the prompt is; a press on it shows, in a tab with the chat, everything the model would be sent if it were sent now, following what is typed: the rendered prompt, its template, the system prompt and response, the inference, and the tools and skills. On a computer its files are in `state/chat/`; in a browser, in the page's storage. The model is the only thing it asks over the network, and nothing is asked before a press. It takes the height its column has left, as the workspace does. Where there is room, the files are at the left, the terminal under the middle, and the messages at the right; with less, the messages have one pane beside them; and where not even two fit, everything is a tab, one at a time. How large each of these opens, and how small it gets, is in `ui/panes.md` (`chat-...`): every edge between them can be dragged, and the files and the terminal can be put away.

Measures (px): `least-height` 420, `form` 640, `picture-height` 320, `mockup` 480, `voice-width` 144, `voice-height` 20 · Holds: nothing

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

Columns inside a page's own column: a narrow one for what is read first beside a wide one for the rest. Each column's words say which it is: `narrow` takes about a quarter, `wide` what is left. Where the two do not fit side by side (a narrow window, a phone), each takes the whole width and they follow one another, in the order written: so a narrow column written first is on the left in a wide window and on top in a narrow one. With one of each, the edge between them can be dragged (`columns-narrow` in `ui/panes.md`).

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

Named fields, one under another. Given an object, it fills that in: a field for each of its values, typed or picked as the object says, then the button that keeps them. In a component it changes the record shown. What is refused stays as it was typed, and why is said over the button.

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

A box to type in: one line, or many with the look `lines`. A box of lines numbers them and is in the fixed-width font. As a number, it has a button on each side that takes one away or adds one; as a date, a day is picked from a calendar and written `2026-05-01`. Its hint shows while it is empty; its value is what is in it at first.

| Key | Takes |
|---|---|
| `hint` | text, optional (on its own line) |
| `value` | text, optional |

Looks: `line` (default), `lines`, `number`, `date` · Holds: nothing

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

Words, with quieter words about them after. As a heading, it heads a group on a page; the page's own name is `page-title`. As a figure, it is a number, or the one sentence of a page, to read from across the room; its quieter words stand beside it on one line; in a narrow window they have two lines under it, also when they fill only one, so nothing moves when they change. Quiet, it is said softer than the words around it. As code, it is text shown as it was written (a plan with its check boxes, a file): in the fixed-width font, so marks and indents line up, every line break kept, a line too long for its place wrapped, in a quiet box of its own; its quieter words go under the box. As a line, the same is one line high whatever it says, cut at its end. As a name, it names what stands under it, in two lines at the most. Under, its quieter words stand over it: what it is about. `state` puts the mark a `status-line` has for it before a figure.

| Key | Takes |
|---|---|
| `text` | text (on its own line) |
| `about` | text, optional |
| `state` | text, optional |

Looks: `plain` (default), `heading`, `figure`, `quiet`, `code`, `line`, `name`, `under` · Holds: nothing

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

### map

Who works, as a tree: the one that all come from on top, a line from there to each that it gave work to, and from those to theirs. It holds `place` elements in the order they were given, and works out where each stands: those that go on at once beside each other, and one that waits for others under them. A line ends in the colour of work where somebody is at work, and in the one of a question where the person is asked. Only the map draws the lines. Where they do not all fit beside each other, those of which nothing goes on stand in rows under the tree; where that is not enough, and in a map narrower than `folds`, each has a line of its own, one under the other, further in than the one it came from. It is laid out as it is where the map is at its narrowest, with something open beside it (`beside`): so nothing goes up or down when a place is opened. The arrow keys go to the nearest place in their direction, and Enter opens it. While one is open, the next is opened as one comes to it.

Measures (px): `folds` 420, `place` 168 · Holds: any elements

```markdown
- map
  - place: The one who leads
    - name: The one who leads
    - sign: now
    - key: all
    - about: looks at what was made
    - foot: 12 calls
    - state: working
  - place: One, at work
    - name: One
    - sign: now
    - key: one
    - within: all
    - state: working
    - about: writes the page
  - place: Another, to come
    - name: Another
    - within: all
    - after: one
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

### model-chip

Who thinks for the app, as a small button: its list has every model that does, and a press on one uses it from now on. It leads to adding one and to the page Models.

Holds: nothing

```markdown
- model-chip
```

### models

Who thinks, who hears and who speaks: for each, every model there is, the one in use first, how it stands, and what can be set of it, as its own file describes it. A press uses another at once (`change_model`, `set_voice`), fetches its files after a yes, or takes one of the person's away after one. "Add a model" opens the adding in its place: what runs on this computer, the programs there are, what else the person's own servers have, or an address and its key.

Holds: nothing

```markdown
- models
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

The name of the page shown, heading it. The page's file says it, as it says the breadcrumb. `about` is one quieter line under it: what the page is for. As a hero, it heads a page that is one box to type in: larger, in the middle, with the page's picture above it.

| Key | Takes |
|---|---|
| `about` | text, optional (on its own line) |

Looks: `plain` (default), `hero` · Holds: nothing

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

### pick

One of several things to look at, beside the others: pressed, it is the one that is shown, and `open` holds any words while it is. `about` are quieter words after it. As a `tab` it is one of the pages of what is open; as a `line` it takes the whole width, with `about` at the end of the line, `deep` steps of its own further in; as `code` the same in the letters of code, for what somebody did and what it gave. Without a `call` it is only read. `fold` is `open` or `shut` for one that others stand under. `sign` says how it stands: | sign | means | |---|---| | `good` | seen by somebody else, and good | | `made` | handed in, and nobody tried it yet | | `now` | at work at this moment | | `waits` | its turn, and it waits: for the model, for another | | `you` | the person is asked | | `wrong` | found wrong | | `again` | put to it again | | `untried` | made, and nobody could try it | | `stuck` | it could not go on | | `off` | stopped by the person | | `left` | left out: the person wants it no more | | `said` | what the person said themselves: nobody judged it | | `next` | to come | | `did`, `failed` | a call that worked, and one that did not | | `seen` | a file that somebody opened |

| Key | Takes |
|---|---|
| `text` | text (on its own line) |
| `about` | text, optional |
| `sign` | text, optional |
| `fold` | text, optional |
| `deep` | text, optional |
| `open` | text, optional |
| `call` | tool: the lines inside are what it is called with |

Looks: `chip` (default), `tab`, `line`, `code` · Holds: nothing

```markdown
- pick.chip: builder
  - sign: good
  - open: yes
```

### place

One place on a `map`: a sign, the name of what is done there, what goes on in it at this moment, and at its foot what it took until now. It is opened with a press or with Enter. `spoken` is all of it in one sentence, for whoever cannot see it. `sign` is one of a `pick`'s. `state` is `working` where somebody is at work in it at this moment, `needs-you` where the person is asked, and nothing else. `open` holds any words while it is the one that is open. A place that others come from has a `key`, and each of those names it with `within`. `after` has the keys of those beside it that have to be done first, with a space between them. The one with no `within` is the one that all come from.

| Key | Takes |
|---|---|
| `spoken` | text (on its own line) |
| `name` | text |
| `about` | text, optional |
| `foot` | text, optional |
| `sign` | text, optional |
| `key` | text, optional |
| `within` | text, optional |
| `after` | text, optional |
| `state` | text, optional |
| `open` | text, optional |
| `call` | tool: the lines inside are what it is called with |

Holds: nothing

```markdown
- place: The one who leads
  - name: The one who leads
  - sign: now
  - key: all
  - about: looks at what was made
  - foot: 12 calls
  - state: working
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

### quest-box

The box that gives the super agent something to do, with a button that gives it; Enter does too. It is the chat's own box: dictated into, the words mended by the model; always listening for the wake word; and what came of a quest read aloud, in its nutshell. What is said here is one quest, in the person's own words. With a `quest`, it is a smaller box for what the person says to that one: to all of it, or about one `item`, which is sent back with those words. It keeps its words until they are sent, also when what is around it changes. With a `question` of that one, by its number, they are the answer to it.

| Key | Takes |
|---|---|
| `hint` | text, optional (on its own line) |
| `quest` | text, optional |
| `item` | text, optional |
| `question` | text, optional |
| `button` | text, optional |

Holds: nothing

```markdown
- quest-box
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

One thing in a list of things that run: a small mark in the theme's colour for how it stands, its name, and under it a few quieter words, cut to one line where they are too long. Pressed, with the pointer or the keyboard, it does one thing: opens what it names. `state` is how it stands, one of five words: `needs-you` (the theme's warning colour, a full dot), `working` (the accent, a full dot), `waiting` (quiet, a ring), `failed` (the error colour, a full dot), `ended` (the quietest, a ring); or, of a thing that is kept, whose it is: `yours` or `changed` (the accent, a full dot), `shipped` (the quietest, a ring); any other word is drawn as `waiting`. `open` holds any words while it is the one shown, which marks the line as a picked page is marked, and nothing otherwise.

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

One thing as a tile, to be read at a glance among others of its size: a small picture of what kind of thing it is, a mark for how it stands at the other end of that line, its name under them, and under the name one line of quieter words (two where the thing does not run), cut where they are too long. Pressed, with the pointer or the keyboard, it does one thing: opens what it names. `state` is how the thing stands, one of the five words a `status-line` takes, with the same mark: `needs-you`, `working` and `failed` (a full dot, and the tile is tinted with that state's colour, so one that is active reads apart from the rest), `waiting` (a ring), `ended` (a ring, and its words quieter). With no state there is no mark: the tile is a thing that does not run. `icon` names the picture (`crates/app/src/icons.rs`); with neither, the name comes first. `meter` holds a number from 0 to 100 while the thing has a measure (memory in use, of the most it may use), drawn as a small bar at the tile's foot. `open` holds any words while it is the one shown, which marks the tile as a picked page is marked. As a figure, its name is a number to read from across the room, with no picture and no mark: the words under it say what it counts.

| Key | Takes |
|---|---|
| `name` | text (on its own line) |
| `about` | text, optional |
| `icon` | text, optional |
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
`## data`, each value with its kind: `text`, `text, optional`, `lines, optional`
(typed in a box of numbered lines), `folder, optional`
(typed, or picked from the system's folders), `list` (commas between),
`yes or no` (a switch), `number` (optional too, or `number, default 21`: what it is
where nobody gives another), `date` (`2026-12-24`, optional too),
`one of themes` (picked from another object's records, not typed), or one the
app counts each day and nobody types: `days until due`, `days since watered`,
`days until watered + every` (`every` a number of the record). Inside a value, `- hint: ...` is what its box says while empty.
Every record also has an `id`.

`## source`, then `- app`, says the app fills it while it runs (`live.rs`);
`- app: one`, that it has one record, always there.
Left out, records ship from `ui/data/<object>/` and are kept as they are
added (`save-data`).

### agents-work, from the app

Where the chat's agents work: in the sandbox or on this computer, when a command on the computer waits for the person's yes, the folder there that each agent's own is in, and whether an agent that works elsewhere may ask for it. Only the person changes it. Where agents cannot work on this computer it has no heading, and is not shown.

| Value | Kind | Hint |
|---|---|---|
| `heading` | text, optional | — |
| `place` | one of places | — |
| `asks` | one of asks-first | — |
| `home` | text | ~/dry |
| `agents-may-ask` | one of on-off | — |

### app-tiles, from the app

The app itself, the dashboard's tiles: the theme it wears and in which variation, its font, the pet beside it, and what its state is kept in (a database, or files) with how much that is. A press opens the settings, or the state page for what is kept. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `icon` | text, optional | — |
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

### asking-there, from the app

What this app may ask of a server it is paired with, each by its button's words: `ask` for the sessions that run there, `shell` for a new shell on it. None where this app cannot connect to a server, as in a browser.

| Value | Kind | Hint |
|---|---|---|
| `ask` | text | — |
| `shell` | text | — |

### asks-first, from the app

When a command on this computer waits for the person's yes, a record each.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `about` | text | — |

### builds, from the app

The last runs that were told something, newest first, each in numbers: what was asked (`asked`), how it stands (`state`, one of the five words of `running`, and `doing` in words), the model it asks, how long its models and tools worked (`time`: what it waited for you is not in it), how many answers the model gave, how many tool calls were done, how many of those failed, and the tokens read and written over the whole run. Give two runs the same first words and another model each, and they show side by side how each did. `to` is what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `asked` | text | — |
| `doing` | text | — |
| `state` | text | — |
| `model` | text | — |
| `time` | text | — |
| `answers` | text | — |
| `calls` | text | — |
| `failed` | text | — |
| `read` | text | — |
| `wrote` | text | — |
| `to` | text | — |

### changed, from the app

The files the open instance changed with its own tools, against what they were before: the title says how much, the lines say what.

| Value | Kind | Hint |
|---|---|---|
| `title` | text | — |
| `lines` | text, optional | — |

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
| `icon` | text, optional | — |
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

### earlier-pictures, from the app

The pictures the open instance wrote before its newest one, the newest of them first, as `newest-picture` has it: at most eleven. One that was written over is among them as it was, while the app runs.

| Value | Kind | Hint |
|---|---|---|
| `source` | text | — |
| `about` | text | — |
| `time` | text | — |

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
| `icon` | text, optional | — |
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
| `icon` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### engines, from the app

The engines there are to start an instance of, from the files in `engines/`, the app's own and then the person's, in the state or in the folder `personal/`: each one's name, and what its file says it is for, in its first words, or why its file cannot be read. A record's id is the engine's name, as `start-instance` takes it. There is none where no instance may be started from here: on a phone that is connected to no server, or on a server that lets its clients steer and not start.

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
| `icon` | text, optional | — |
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

### fonts, from the app

The fonts text can be drawn in: first the shown theme's own, then each one the app carries or this machine has.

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

The instance open on its page, when one is: its name, what it is doing, where its files are, and the box for what to tell it next. `stop`, `retry`, `shorten` and `terminal` hold a button's words while that button can be used, and nothing otherwise, so the button shows only then. `phase` says where its run is in its engine's phases, and is there only for an engine that has phases.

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
| `terminal` | text, optional | — |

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

The keys in force, a line each, in the order of the files they are read from: the app's own (`ui/keys.md`), then the shown theme's, then the person's (`state/keys.md`), the last that binds a chord winning. `chord` is the chord as a file writes it, `keys` the same as this machine's keyboard has it (`cmd` is `ctrl` off a Mac), `does` what it does in the palette's words, or the tool it calls and what with, and `from` the file it comes from, in words. A chord bound to `nothing` is not in force, so it is not listed.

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

### loop-asks, from the app

What the mission that is open asks the person, one record or none, as `loops-asks` has it: for where the map, and what stands over it, is not to be seen.

| Value | Kind | Hint |
|---|---|---|
| `quest` | text | — |
| `asks` | text, optional | — |
| `thing` | text, optional | — |
| `question` | text, optional | — |
| `advised-1` | text, optional | — |
| `answer-1` | text, optional | — |
| `advised-2` | text, optional | — |
| `answer-2` | text, optional | — |
| `advised-3` | text, optional | — |
| `answer-3` | text, optional | — |
| `advised-4` | text, optional | — |
| `answer-4` | text, optional | — |
| `own` | text, optional | — |
| `own-send` | text, optional | — |
| `go-on` | text, optional | — |
| `forget` | text, optional | — |

### loop-lines, from the app

What the page that is open says, line by line; `loop-line` draws one. `said` is what somebody said and `thought` what a model said to itself, with who and when `over` it. `text` is a line that can be pressed, for what `page`, `step`, `file` and `item` say, and `event` one that is only read. `called` is a call and `gave` what it gave, with the sign of how it `went`. `changed` are changed lines with their `numbers`, `full` how long a prompt is and `part` one part of it, each with its `share` of 100. `see` leads to what the `see-…` say. `stop` ends the program `name` that runs in `folder`.

| Value | Kind | Hint |
|---|---|---|
| `quest` | text | — |
| `item` | text, optional | — |
| `over` | text, optional | — |
| `said` | text, optional | — |
| `thought` | text, optional | — |
| `text` | text, optional | — |
| `event` | text, optional | — |
| `sign` | text, optional | — |
| `at` | text, optional | — |
| `fold` | text, optional | — |
| `deep` | text, optional | — |
| `open` | text, optional | — |
| `page` | text, optional | — |
| `step` | text, optional | — |
| `file` | text, optional | — |
| `called` | text, optional | — |
| `gave` | text, optional | — |
| `went` | text, optional | — |
| `heading` | text, optional | — |
| `words` | text, optional | — |
| `code` | text, optional | — |
| `changed` | text, optional | — |
| `numbers` | text, optional | — |
| `picture` | text, optional | — |
| `picture-about` | text, optional | — |
| `full` | text, optional | — |
| `part` | text, optional | — |
| `part-about` | text, optional | — |
| `number` | text, optional | — |
| `share` | text, optional | — |
| `quiet` | text, optional | — |
| `see` | text, optional | — |
| `see-page` | text, optional | — |
| `see-step` | text, optional | — |
| `see-item` | text, optional | — |
| `see-file` | text, optional | — |
| `link` | text, optional | — |
| `address` | text, optional | — |
| `run` | text, optional | — |
| `end` | text, optional | — |
| `stop` | text, optional | — |
| `name` | text, optional | — |
| `folder` | text, optional | — |
| `forget` | text, optional | — |

### loop-log, from the app

The working log of what is open, line by line, as `loop-lines` has any other page: it stands apart since it is read from its end, where the newest is.

| Value | Kind | Hint |
|---|---|---|
| `quest` | text | — |
| `item` | text, optional | — |
| `over` | text, optional | — |
| `said` | text, optional | — |
| `thought` | text, optional | — |
| `text` | text, optional | — |
| `event` | text, optional | — |
| `sign` | text, optional | — |
| `at` | text, optional | — |
| `fold` | text, optional | — |
| `deep` | text, optional | — |
| `open` | text, optional | — |
| `page` | text, optional | — |
| `step` | text, optional | — |
| `file` | text, optional | — |
| `called` | text, optional | — |
| `gave` | text, optional | — |
| `went` | text, optional | — |
| `heading` | text, optional | — |
| `words` | text, optional | — |
| `code` | text, optional | — |
| `changed` | text, optional | — |
| `numbers` | text, optional | — |
| `picture` | text, optional | — |
| `picture-about` | text, optional | — |
| `full` | text, optional | — |
| `part` | text, optional | — |
| `part-about` | text, optional | — |
| `number` | text, optional | — |
| `share` | text, optional | — |
| `quiet` | text, optional | — |
| `see` | text, optional | — |
| `see-page` | text, optional | — |
| `see-step` | text, optional | — |
| `see-item` | text, optional | — |
| `see-file` | text, optional | — |
| `link` | text, optional | — |
| `address` | text, optional | — |
| `run` | text, optional | — |
| `end` | text, optional | — |
| `stop` | text, optional | — |
| `name` | text, optional | — |
| `folder` | text, optional | — |
| `forget` | text, optional | — |

### loop-opened, from the app

What is open beside the map, one record or none: a mission, or one who works on it (`item`; `parent` is the way back to all of it then). `took` is what it took until now, in one line, and `took-page` the page that a press on it opens. `say` is what its box asks for and `tell` the button of that.

| Value | Kind | Hint |
|---|---|---|
| `quest` | text | — |
| `item` | text, optional | — |
| `name` | text | — |
| `parent` | text, optional | — |
| `close` | text, optional | — |
| `stop` | text, optional | — |
| `go-on` | text, optional | — |
| `took` | text, optional | — |
| `took-open` | text, optional | — |
| `took-page` | text, optional | — |
| `say` | text, optional | — |
| `tell` | text, optional | — |

### loop-places, from the app

Who works on the mission that the map shows, as the element `place` has it: first the mission itself, then what it is to have, with who leads each, then who works for them. `item` is the name of the one a press opens, and `page` the page of it where that is not the first.

| Value | Kind | Hint |
|---|---|---|
| `spoken` | text | — |
| `quest` | text | — |
| `item` | text, optional | — |
| `page` | text, optional | — |
| `name` | text | — |
| `sign` | text, optional | — |
| `about` | text, optional | — |
| `foot` | text, optional | — |
| `key` | text, optional | — |
| `within` | text, optional | — |
| `after` | text, optional | — |
| `state` | text, optional | — |
| `open` | text, optional | — |

### loop-tabs, from the app

The pages of what is open: what was said and done, its goal, its files, its calls, what it made to look at, and what it runs. Each is there once it has something.

| Value | Kind | Hint |
|---|---|---|
| `text` | text | — |
| `quest` | text | — |
| `page` | text | — |
| `open` | text, optional | — |
| `item` | text, optional | — |

### loops-asks, from the app

What only the person can answer, one record or none: the question that waits longest. `question` is the number it is answered by, and `thing` the exact command where it is about one. The answers are `advised-1` or `answer-1` and so on: the button of the one that is advised is the first of the two. `own` is what the line for an answer in the person's own words says; a command is answered by yes or no alone, so it has none. A mission that could not go on stands here too: it has no question, but `go-on` and `forget`.

| Value | Kind | Hint |
|---|---|---|
| `quest` | text | — |
| `asks` | text, optional | — |
| `thing` | text, optional | — |
| `question` | text, optional | — |
| `advised-1` | text, optional | — |
| `answer-1` | text, optional | — |
| `advised-2` | text, optional | — |
| `answer-2` | text, optional | — |
| `advised-3` | text, optional | — |
| `answer-3` | text, optional | — |
| `advised-4` | text, optional | — |
| `answer-4` | text, optional | — |
| `own` | text, optional | — |
| `own-send` | text, optional | — |
| `go-on` | text, optional | — |
| `forget` | text, optional | — |

### loops-done, from the app

Each mission that is done, the last one first, and what was made before there were missions: with its name, the sign of how it stands (as the element `pick` has it) and the same in a few words (`foot`); `spoken` is all of it in words. `state` is there while somebody is at work on it, or while it needs the person. `line` is its name where the map does not show it. `run` starts what it made, and `end` ends that.

| Value | Kind | Hint |
|---|---|---|
| `quest` | text | — |
| `name` | text | — |
| `line` | text, optional | — |
| `sign` | text, optional | — |
| `foot` | text, optional | — |
| `state` | text, optional | — |
| `spoken` | text, optional | — |
| `open` | text, optional | — |
| `run` | text, optional | — |
| `end` | text, optional | — |

### loops-going, from the app

Each mission that is not done, in the order they were given, with its name, the sign of how it stands (as the element `pick` has it) and the same in a few words (`foot`); `spoken` is all of it in words. `state` is there while somebody is at work on it, or while it needs the person. `line` is its name where the map does not show it. `run` starts what it made, and `end` ends that.

| Value | Kind | Hint |
|---|---|---|
| `quest` | text | — |
| `name` | text | — |
| `line` | text, optional | — |
| `sign` | text, optional | — |
| `foot` | text, optional | — |
| `state` | text, optional | — |
| `spoken` | text, optional | — |
| `open` | text, optional | — |
| `run` | text, optional | — |
| `end` | text, optional | — |

### loops-said, from the app

What is said around those who work on the super agent's page, in the app's language. `needs` is the counted sentence, with `state` while something needs the person or somebody is at work, and `stand` how many are at work at this moment. `stop-all` is the button that stops every mission. `note` is what the person has to know about where the work goes on. `others` stands over those that are not on the map, and `all` or `fewer` is the button for the rest of what is done.

| Value | Kind | Hint |
|---|---|---|
| `needs` | text, optional | — |
| `stand` | text, optional | — |
| `state` | text, optional | — |
| `stop-all` | text, optional | — |
| `note` | text, optional | — |
| `others` | text, optional | — |
| `all` | text, optional | — |
| `fewer` | text, optional | — |

### low-powers, from the app

When what moves by itself is drawn less often, a record each: as the system says, always, or never.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `about` | text | — |

### machine-tiles, from the app

The Linux machines in use, the dashboard's tiles: whose each is (a session's, or an instance's), and the memory in use inside it against the most it may use, in words and as the tile's meter. A press opens the session or the run it belongs to. There is none where no Linux machine runs. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `icon` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### marks, from the app

How freely an agent may call a tool of the app's: freely, after the person's yes each time, or never.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `about` | text | — |

### model-tiles, from the app

The models kept to be asked, the dashboard's tiles: each endpoint file by its name, and the one a new run asks when nothing else is said marked as working. A press opens the models page, where one is added. With none kept there is none, and the home page says so where a run is started. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `icon` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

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

A new run of the engine the home page shows, started by its first words: one box and one button. `about` says what a press does, or, while no model is kept, what is missing and where to add one. What is typed goes to the tool `start-run`. None while the engine is a program with its own tools, which `own-run` starts.

| Value | Kind | Hint |
|---|---|---|
| `about` | text | — |
| `words` | text, optional | What it should do |

### newest-picture, from the app

The picture the open instance, or a tool it uses, wrote last in its folder: a render, a chart, a drawing, by any engine. It is here by itself a moment after it was written, while the instance works on, and only once its file is whole. There is none until there is a picture (PNG or JPEG). `source` is what an `image` shows, `about` its file and when it was written, `time` only when.

| Value | Kind | Hint |
|---|---|---|
| `source` | text | — |
| `about` | text | — |
| `time` | text | — |

### notices, from the app

What waits for the person: a change to a page, a component, an object or a pet not confirmed yet, or a file that could not be used, and why. With nothing wrong there are none. A change that waits says what it is a change to (`kind` and `name`) and which one it is (`change`), and `keep` and `drop` hold its two buttons' words; nothing else has them.

| Value | Kind | Hint |
|---|---|---|
| `title` | text | — |
| `about` | text | — |
| `kind` | text, optional | — |
| `name` | text, optional | — |
| `change` | text, optional | — |
| `keep` | text, optional | — |
| `drop` | text, optional | — |

### on-off, from the app

What a switch may be: on, or off.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |

### own-run, from the app

A new run of a program that works with its own tools, as it does in the person's terminal: shown on the home page while its engine is one, instead of `new-run`. `about` says what it can do here, `line` the command that is run, and `mode` how it asks, by the program's own word for it. What is typed goes to the tool `start-run`.

| Value | Kind | Hint |
|---|---|---|
| `about` | text | — |
| `line` | text | — |
| `words` | text, optional | What it should do |
| `folder` | folder, optional | — |
| `mode` | one of own-ways | — |
| `its-model` | text, optional | The one it is set to |

### own-tools, from the app

The person's own tools that are to stand on the dashboard: each is a file of theirs, `tools/{name}.md` in their folder, with the line `shows: dashboard` (the kind `tool`). `name` is what the file says it is for, `says` what it said last, `about` when that was, and `look` the words on its button, on the computer it runs on. One the person did not let run yet says what it runs instead, and its button lets it: from then on it is looked at again by itself, as often as its line `every` says. There is none where nobody made one.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text | — |
| `about` | text, optional | — |
| `look` | text, optional | — |

### own-ways, from the app

The ways the program of the home page's engine asks before it does something, by its own words for them, as its model's file lists them.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |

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

Everything the command palette lists, a line each, in the order it shows them while nothing is typed: every page a person is shown the way to; everything that runs (the object `running`, in its order), which a press opens; a line to go to the next thing that needs the person; what the workspace's panes can be told (split, close a tab, the next tab and pane, move a tab, more room and less, only this pane); every kind of session there is to start here, in each mode it can run in, and every engine; the shown theme's variations and every theme; what the open instance and the open session can be told with one press (stop, try again, shorten its run), while they can; and every binding of the keys file that is none of those. Built from what the other objects hold, so nothing is listed here that the app does not have. `name` is what the line says, `kind` a few words on what it is (`page`, `instance`, `session`, `task`, `workspace`, `start a session`, `theme`, `key`), `keys` the chord bound to the same call in the keys file, as this machine's keyboard has it, and `state` how a thing that runs stands (one of the five words of `running`). `tool` is the tool a press calls, as the app calls it, and `with` what it is called with, as JSON. No tool that needs words typed is listed: a palette that then asks for a name, a folder and a text is a form.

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

### part-lines, from the app

What the page Every part lists: each kind of thing there is, or each thing of the one that is open. `state` is whose it is: `shipped`, `yours`, `changed`, one that ships with yours over it, or `gone`, one that ships and was taken away. A press opens `kind`, and in it `thing`.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `about` | text, optional | — |
| `state` | text | — |
| `kind` | text | — |
| `thing` | text, optional | — |

### part-open, from the app

What the page Every part has open: every kind, one kind, or one thing. `note`, or its `title` and what there is to say `about` it, and the way back (`back`, to `back-kind`). Of one thing: `shown`, its text where it is only read; `said`, what there is to say where it has none; `values`, the heading of its values; `copy`, before the button that copies its `text`. A change that waits: `waits`, its `changes`, which one it is (`change`), and `keep` and `drop`. How it is taken away: `remove`, with what that means and does, asked about first, or `take-away`, which waits; or `used`, why not now.

| Value | Kind | Hint |
|---|---|---|
| `title` | text, optional | — |
| `note` | text, optional | — |
| `about` | text, optional | — |
| `warning` | text, optional | — |
| `said` | text, optional | — |
| `back` | text, optional | — |
| `back-kind` | text, optional | — |
| `kind` | text, optional | — |
| `name` | text, optional | — |
| `waits` | text, optional | — |
| `changes` | text, optional | — |
| `change` | text, optional | — |
| `keep` | text, optional | — |
| `drop` | text, optional | — |
| `shown` | text, optional | — |
| `values` | text, optional | — |
| `values-about` | text, optional | — |
| `copy` | text, optional | — |
| `text` | text, optional | — |
| `remove` | text, optional | — |
| `remove-about` | text, optional | — |
| `remove-then` | text, optional | — |
| `take-away` | text, optional | — |
| `used` | text, optional | — |
| `used-by` | text, optional | — |

### part-text, from the app

The text of the thing that is open on the page Every part, to change and save, or that of a new one. `name` is blank where it can only be saved under another: the one that ships stays. `title` and `about` head a new one.

| Value | Kind | Hint |
|---|---|---|
| `title` | text, optional | — |
| `about` | text, optional | — |
| `name` | text, optional | a-name-for-it |
| `text` | lines, optional | — |
| `save` | text, optional | — |

### part-values, from the app

Each value of the thing that is open on the page Every part, to be set by itself: the rest of its text stays as it is. Left empty, it is taken away.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `value` | text, optional | — |

### permissions, from the app

Every ability of the app that the system, the browser or the person decides: what it is, what does it, how it stands, and who gives it and takes it back. One of `ready`, `will-ask`, `refused` and `not-here` is there, and holds the word for it. `ask` is there when the system can be made to ask the person, and `settings` when its settings can be opened. An agent may read these; it can change none.

| Value | Kind | Hint |
|---|---|---|
| `group` | text, optional | — |
| `name` | text | — |
| `about` | text | — |
| `source` | text | — |
| `ready` | text, optional | — |
| `will-ask` | text, optional | — |
| `refused` | text, optional | — |
| `not-here` | text, optional | — |
| `ask` | text, optional | — |
| `settings` | text, optional | — |

### pets, from the app

Every pet there is to pick: those the app ships, those saved, then none.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |

### places, from the app

The places agents can work in here: a record for each that this build has.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `about` | text | — |

### preferences, from the app

What the person picked: the page shown, the pet and what it reacts to, when power is saved, the theme, the variation, the font and the language. There is one; a change shows at once, and at every start, but for the page: `opens` is the one the app opens on, the dashboard until another is picked.

| Value | Kind | Hint |
|---|---|---|
| `page` | one of pages | — |
| `opens` | one of pages | — |
| `pet` | one of pets | — |
| `reactions` | one of reactions | — |
| `saving` | one of low-powers | — |
| `theme` | one of themes | — |
| `variation` | one of variations | — |
| `font` | one of fonts | — |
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
| `icon` | text, optional | — |
| `state` | text, optional | — |
| `meter` | text, optional | — |
| `open` | text, optional | — |
| `to` | text | — |

### running, from the app

Everything that runs, in one list: each engine instance, each terminal session and each task of the super agent that goes on, the ones that need the person first. The window's frame shows it on every page (`running` in `ui/layout.md`), a line each (`ui/components/running-line.md`). Its id is the instance's, the session's or the task's. `what` is the engine's name, the session's kind or `task`; `where` says where it runs, in a few words ("On this computer", "In a Linux machine", "On another dry"); of a task that is not said here. `state` is one of five words, the same for every kind. `needs-you`: a task asked, went wrong, or its model said nothing for long; an instance waits for the person's yes or no to a call; a session's program rang the terminal's bell since the person last looked at its terminal or typed into it. `working`: somebody is at work in a task; an instance's model is asked or a tool of its runs; a session's program runs, or is being started. `waiting`: an instance is done with its turn and waits for words. `failed`: an instance's last step failed; a session could not start. `ended`: an instance was stopped; a session's program ended. The bell is the only sign a terminal session gives that it needs the person: a program in a terminal says nothing else the app can read. One that waits without ringing shows as `working`, and one that rings for another reason shows as `needs-you` until its terminal is looked at. They come in this order: `needs-you`, `working`, `waiting`, `failed`, `ended`; within one state, the one that changed last first where the app knows (an instance's count of changes), then by number. `doing` is what it is doing or wants now, in a few words. `open` holds the name of its page (`instance`, `server`, `super-agent`) while it is the one that page has open, and nothing otherwise: the frame marks its line while that page is the one shown. A task's `doing` ends with a clock: how long that has gone on. A task that the person stopped is not listed.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `what` | text | — |
| `where` | text, optional | — |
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
| `icon` | text, optional | — |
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

### speech-languages, from the app

Every language to dictate in and be read to in, and first the app's own. Whether this device recognises one is said when it is used.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |

### speech-voices, from the app

The voices this device has for the language spoken, and first the language's own.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |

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

The dashboard's summary, three figures to read from across the room: how many things need the person (what runs and asks, and each change to the app that waits), how many run, and the memory the Linux machines use of the most they may (with none in use, how many there are: none). `name` is the figure, `says` what it counts. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `icon` | text, optional | — |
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

Every value the app is drawn with, as shown now: a colour, a size, a part of a text style or a picture, and the layer it comes from. A value is read through three layers, the last that sets it winning: built in, then the picked theme, then yours. A change here is yours: it is kept in the preferences, on top of whichever theme is picked. Left empty, yours is taken away.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `about` | text | — |
| `value` | text, optional | — |
| `from` | text | — |

### tool-marks, from the app

What an agent may do in the app, and how freely: see, change and remove each kind of thing it keeps, and call each of its other tools. As the app ships them, until the person changes one. Those that are the person's alone are not here, since nothing opens them. An agent may read these; only the person changes one.

| Value | Kind | Hint |
|---|---|---|
| `group` | text, optional | — |
| `name` | text | — |
| `about` | text | — |
| `mark` | one of marks | — |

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

### voice, from the app

How the app hears and speaks: the language, the voice that reads aloud and how fast, the wake word, how long a silence sends a command, and whether dictated words are mended. There is one; a change counts from the next word on.

| Value | Kind | Hint |
|---|---|---|
| `language` | one of speech-languages | — |
| `voice` | one of speech-voices | — |
| `speed` | text | 1 is the voice's own; 0.5 to 2 |
| `wake-word` | text | 4 letters or more |
| `silence` | text | Seconds, 0.5 to 10 |
| `mending` | one of on-off | — |

### waiting, from the app

What waits for the person now, the dashboard's first look: each instance that asks for a yes or no, with its question in a line, and each session whose program rang the bell. In the order the list of what runs has them. With nothing waiting there is none. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's name, `says` one line on how it stands, `state` one of the five words of `running` where the thing runs, `meter` a number from 0 to 100 where it has a measure, `open` any words while it is the one shown, and `to` what a press opens, as the tool `go-to` takes it.

| Value | Kind | Hint |
|---|---|---|
| `name` | text | — |
| `says` | text, optional | — |
| `icon` | text, optional | — |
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
| `agents-work-card` | Where the agents work, and when a command on this computer asks, each picked in place. It is there only where agents can work on this computer: elsewhere there is nothing to pick. |
| `app-card` | The app as it runs: its look, and how much it keeps. It changes when the app does. |
| `artifact-card` | One artifact of an instance: its name, its kind, what that kind means, and what the model is shown of it now, as it was written: a plan's check boxes and indents line up. |
| `asking-there-card` | The two buttons that ask something of the server this app is paired with: its sessions, and a new shell on it. They are not there where this app cannot connect. |
| `build-card` | One run in numbers: what it was asked, how it stands, and what it took. A press on its name opens the run. |
| `changed-file` | One file an instance changed: how much, and the lines. |
| `connect-card` | The two ways to connect to a server, each a box of its own: the link its pairing card shows, or its address, to see its check words first. |
| `connection-card` | This app's connection to a server: how it stands, what the server refused last, and the button that ends it. |
| `earlier-picture` | A picture an instance wrote before its newest, small, in a line with the others so that they can be compared. A press on its time shows it large. |
| `engine-heading` | The engine the home page shows: its name, and what it is for. |
| `far-server-card` | The server this app is paired with, as it last answered about its sessions: how many it has, and what this device may do there, or why it could not be asked. |
| `far-session` | One session that runs on the server this app is paired with, and the button that attaches to it: it then shows among this app's own sessions, and is typed into from here, as by a remote control. |
| `instance-panel` | The instance open on its page: what it is doing, the phase of its work when its engine has phases, where its files are, a box for what to tell it next, and the buttons that stop it or try again. |
| `key-line` | One key in force: what it does, the chord as the keys file writes it and the file it comes from, and at the other end the keys as this machine's keyboard has them. |
| `looked-card` | A server looked at by its address: its check words, and the box for its code, to give only when its own screen shows the same words. |
| `loop-head` | The head of what is open beside the map: its name, how much it took in one line, which a press opens, and what can be done with all of it. Over one who works stands the mission that it is a part of. |
| `loop-line` | One line of what is open beside the map: what was said, thought or called, something to be made, a file, a file's changed lines, a server that runs, or a number. Most lines have only one of these. |
| `loop-place` | Somebody who works, on the map: whose place it is by its name, how it stands, what goes on there at this moment, and what it took until now. |
| `loop-row` | One that is not on the map, in one line: its name, and how it stands. A press shows it there. What it made is started and ended beside it. |
| `loop-say` | The foot of what is open: its own box. What is said here is heard before the next step of whoever it is for: the super agent, or the one that is open. The box at the top of the page always begins a new mission. |
| `loop-tab` | One page of the details of what is open. |
| `loops-note` | How all of them stand, in one sentence counted by the app, with the one button that stops them all; and what the person has to know about where the work goes on: that no model is there, or no computer. |
| `loops-others` | What stands over those that are not on the map. |
| `mark-line` | One thing an agent may do in the app, and how freely, picked in place. |
| `model-choice` | Picks the model the open instance asks from now on. Its run stays. The one it asks already may be picked again, after its file was changed. |
| `new-instance-card` | Starts an instance, in the folder written or in a new one. |
| `new-run-form` | Starts a run of the engine the home page shows with its first words, in one press: the box for the words, and the button. |
| `newest-picture-card` | What an instance draws, large, while it works: the picture it wrote last. The plan it follows and the box to say something about it stand beside it, in the column of the page (`artifact-card`, `instance-panel`). |
| `notice-card` | One thing that waits for the person, and why. |
| `own-run-form` | Starts a run of a program that works with its own tools: what it should do, the folder it works in, how it asks and which of its models. |
| `own-tool-card` | One of the person's own tools as the dashboard shows it: what it is for, what it said last and when, and a button that has it say it anew. The first press lets it run, so what it runs stands above the button. On another device there is none: there they are only read. |
| `palette-line` | One line of the command palette: a mark when the thing runs, its name, and at the other end what kind of thing it is and the keys that do the same. What a press does is the record's own (`tool`, `with`): the palette calls it, so a line here says only how it looks. |
| `pane-empty` | What an empty pane says: that nothing is open in it, what to do about that, and the keys that open the command palette. |
| `pane-mark` | One pane as a small mark, in the row that switches panes where the window is too narrow or too low to show them side by side: its number, and the mark of the thing it shows. The pane with the focus, which is the one shown, is marked as a picked page is. A press gives that pane the focus, and so shows it. |
| `pane-tab` | One tab in a pane's strip: a mark for how its thing stands, its name, cut where the strip is too narrow, and a small button that closes it. The tab its pane shows is marked as a picked page is. A press on its name shows it, and gives its pane the focus. |
| `part-end` | What else can be done with the thing that is open: copy it, put it back as it ships, or delete it, asked about first; or who uses it, while it cannot go. |
| `part-form` | A thing's text in a box of numbered lines, and the name it is saved under. What is wrong with it is said over the button, with its line, and nothing is kept. |
| `part-heading` | What is open on the page Every part, the way back, and a change of it that waits, with its two buttons. |
| `part-line` | One kind of thing, or one thing, in a line: its name, whose it is, and what it is for. A press opens it. |
| `part-value` | One value of a thing, by its name, changed in place. |
| `part-values-heading` | What heads the values of the thing that is open, where it has some. |
| `permission-line` | One ability of the app: its name, how it stands, who decides and what does it, and at the other end its state. A button is there only where pressing it does something: the system is made to ask, or its settings are opened. |
| `project-card` | One project: its name, what it is, and what it uses. |
| `quest-question` | What only the person can answer, whole: the question, the exact command where it is about one, and a button for each answer, the advised one filled; under them a line to write an answer of one's own. One that could not go on stands here too, with the way on. |
| `question-card` | A tool call that waits for the person's yes or no: what it would do, where, and the two answers. |
| `quests-more` | The rest of what is done, or only the last of it. |
| `remote-card` | This Mac's remote control: a phone that scanned a QR picture. Two buttons open a code for one, each with what it lets the phone do: see only, or type as the person. While a code is open they are gone, and `remote-code-card` shows the code; the phone paired is `remote-phone-card`. |
| `remote-code-card` | The code open for a remote control: its QR picture for the phone's camera, the code, until when it works and what the phone that scans it may do, whom that phone replaces, and what its browser will say the first time. One button opens a code whose link names the Mac's address instead of its name, for a phone that does not find the name; the other closes the code. |
| `remote-phone-card` | The phone that is this Mac's remote control: its name, what it may do, the button that changes that (to watch only, or to remote control), and the button that revokes it, behind a dialog that asks first. |
| `running-line` | One thing that runs, as a line in the window's frame: a mark for how it stands, its name, and what it is doing or wants now, cut to one line. A press opens it in the workspace: as a tab of the pane that has the focus, or where it is a tab already. A task is opened on the super agent's map. |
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
| `thing-tile` | One thing as a tile, the same for every kind of thing the dashboard and the home page show: a run, a session, a Linux machine, a device, a model, an engine. Change this file and every tile changes. Its mark and tint say how the thing stands, its name and one line under it say the rest, and a press opens it (`go-to`, with what the record says it leads to). |
| `token-row` | One value the app is drawn with: its name and what it is for on one side; on the other, the layer it comes from and the value itself, changed in place. A colour has a picker beside it. |
| `turn-line` | One thing that happened in a run: who said or did it, what they said, and what came back. |
| `waiting-card` | One thing that waits for the person, and why. A change that waits has two buttons: one keeps it, the other drops it; one that takes something away says so, on the button too. What only says something (`notice-card`) has none. |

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
away; what one shows is changed with `save`, and `remove` puts it
back as shipped, as with every page the app ships but those under
`settings/`, which stay as they are.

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
| `models` | content |
| `server` | content, right |
| `settings` | content, right |
| `super-agent` | content |
| `workspace` | content |
| `settings/every-part` | content, right |
| `settings/keys` | content, right |
| `settings/pairing` | content, right |
| `settings/permissions` | content, right |
| `settings/state` | content, right |

Pages, components and objects can also be added while the app runs
(the tool `save`), with no build: the same files, checked the same way, kept in
`state/`.
