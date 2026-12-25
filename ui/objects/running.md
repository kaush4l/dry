Everything that runs, in one list: each engine instance, each terminal
session and each task of the super agent that goes on, the ones that need the person first. The window's frame shows it
on every page (`running` in `ui/layout.md`), a line each
(`ui/components/running-line.md`). Its id is the instance's, the
session's or the task's. `what` is the engine's name, the session's kind or `task`; `where` says
where it runs, in a few words ("On this computer", "In a Linux machine",
"On another dry"); of a task that is not said here.

`state` is one of five words, the same for every kind. `needs-you`: a task
asked, went wrong, or its model said nothing for long; an
instance waits for the person's yes or no to a call; a session's program
rang the terminal's bell since the person last looked at its terminal or
typed into it. `working`: somebody is at work in a task; an instance's model is asked or a tool of its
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
(`instance`, `server`, `super-agent`) while it is the one that page has open, and
nothing otherwise: the frame marks its line while that page is the one
shown. A task's `doing` ends with a clock:
how long that has gone on. A task that the person stopped is not listed.

## data
- name: text
- what: text
- where: text, optional
- state: text
- doing: text
- open: text, optional

## source
- app
