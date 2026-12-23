The terminal sessions this app keeps, oldest first: each a program in a
terminal, in a folder. On a computer the program is the person's own (the
login shell, `claude`, `codex`); in a browser page it is the shell of a
Linux machine of the session's own, inside the page. Each says what it
runs, where (`about` says both in one line), and how it stands. `mode`
says where its program runs, in a few words ("On this computer", "In this
page"); `uses` holds what its Linux machine uses while it runs in a page,
and nothing otherwise. `open` holds the
words of the button that opens it ("Start again" once its program has
ended, since opening it then starts it again); `stop` holds a button's
words while its program runs, and nothing otherwise, so the button shows
only then.

## data
- name: text
- kind: text
- runs: text
- folder: text
- about: text
- state: text
- mode: text
- uses: text, optional
- open: text
- stop: text, optional

## source
- app
