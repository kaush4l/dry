Everything that runs, in one list: each engine instance and each terminal
session, the ones that need the person first. The window's frame shows it
on every page (`running` in `ui/layout.md`), a line each
(`ui/components/running-line.md`). Its id is the instance's or the
session's. `what` is the engine's name or the session's kind; `where` says
where it runs, in a few words ("On this computer", "In a Linux machine",
"On another dry").

`state` is one of five words, the same for both kinds. `needs-you`: an
instance waits for the person's yes or no to a call; a session's program
rang the terminal's bell since the person last looked at its terminal or
typed into it. `working`: an instance's model is asked or a tool of its
runs; a session's program runs, or is being started. `waiting`: an instance
is done with its turn and waits for words. `failed`: an instance's last
step failed; a session could not start. `ended`: an instance was stopped; a
session's program ended.

The bell is the only sign a terminal session gives that it needs the
person: a program in a terminal says nothing else the app can read. One
that waits without ringing shows as `working`, and one that rings for
another reason shows as `needs-you` until its terminal is looked at.

They come in this order: `needs-you`, `working`, `waiting`, `failed`,
`ended`; within one state, the one that changed last first where the app
knows (an instance's count of changes), then by number. `doing` is what it
is doing or wants now, in a few words. `open` holds the name of its page
(`instance`, `server`) while it is the one that page has open, and
nothing otherwise: the frame marks its line while that page is the one
shown. No time is kept of either kind, so none is shown.

## data
- name: text
- what: text
- where: text
- state: text
- doing: text
- open: text, optional

## source
- app
