Which keys do what, everywhere in the app. A line binds a chord to one of
the app's tools, written as a button's `call:` is: the tool on the line,
and inside it what the tool is called with (`dry --tools` lists every tool
and what it takes). A chord is the keys held, then the key pressed, with
dashes between: `cmd`, `ctrl`, `alt`, `shift`, then a letter, a digit, `f1`
to `f12`, or a key's name (`enter`, `space`, `comma`, `slash`, `up`,
`leftbracket` and `rightbracket` for `[` and `]`).

`cmd` is the Command key on a Mac. On any other machine, and in a browser
there, it reads as `ctrl`.

These are the app's own. Yours go in `state/keys.md`, written the same
way, and are read at the start and at every refresh: a chord you bind
there replaces the one here, and `- cmd-j: nothing` takes one away. A
theme may carry a `keys.md` too; it sits between the two.

While a terminal has the keyboard, what is typed is its program's: only a
chord written with `cmd`, on a Mac, still reaches the app from there, so
the palette and the pages are one press away from inside a terminal and
every `ctrl` chord stays the program's.

Some chords are never bound: `cmd-q`, `cmd-w` and `cmd-r` are the app's
(quit, close the window, read the state again), and `cmd-a`, `cmd-c`,
`cmd-x`, `cmd-v` and `cmd-z` belong to every box that is typed in. And a
browser keeps some for itself, which no page is given: `cmd-n`, `cmd-t`,
`cmd-w` and the same with `shift`, and the chords that go from one of its
own tabs to the next (`ctrl-tab`, and on a Mac `cmd-alt-left`,
`cmd-alt-right` and `cmd-shift-[`, `cmd-shift-]`). So none of those is
used here, and the ones below work in a window and in a browser page
alike: a page that takes a chord keeps it from the browser (`cmd-d` is
then no bookmark, `cmd-[` no step back).

The workspace's chords follow a terminal app's where they can: `cmd-d`
splits to the right and `cmd-shift-d` down; `cmd-]` and `cmd-[` go to the
next tab and the one before; `cmd-o` goes to the other pane, as `o` does
in tmux and Emacs, and `cmd-shift-o` back; `cmd-shift-x` closes a tab
(`cmd-w` stays the window's); `cmd-shift-m` moves a tab to the next pane;
`cmd-alt-up` and `cmd-alt-down` give the pane more room, and less;
`cmd-shift-enter` makes it the only pane.

`cmd-1` to `cmd-7` open the pages in the page list's order: the dashboard,
the chat, the super agent, the agents, the models, the server, settings.

## keys
- cmd-k: open-palette
- cmd-j: open-next-waiting
- cmd-1: set-preferences
  - page: dashboard
- cmd-2: set-preferences
  - page: chat
- cmd-3: set-preferences
  - page: super-agent
- cmd-4: set-preferences
  - page: agents
- cmd-5: set-preferences
  - page: models
- cmd-6: set-preferences
  - page: server
- cmd-7: set-preferences
  - page: settings
- cmd-d: split-pane
  - way: right
- cmd-shift-d: split-pane
  - way: down
- cmd-shift-x: close-tab
- cmd-rightbracket: show-tab
  - to: next
- cmd-leftbracket: show-tab
  - to: previous
- cmd-o: focus-pane
  - to: next
- cmd-shift-o: focus-pane
  - to: previous
- cmd-shift-m: move-tab
  - to: next
- cmd-alt-up: resize-pane
  - by: 5
- cmd-alt-down: resize-pane
  - by: -5
- cmd-shift-enter: only-this-pane
- cmd-shift-s: start-session
  - kind: shell
- cmd-shift-e: start-instance
  - engine: helper
  - open: home
