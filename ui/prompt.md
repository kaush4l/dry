What the shell in the app's own Linux machine writes before each command:
its parts, in order. On this computer, and on any other, the shell and its
prompt are the person's own, and nothing here touches them.

| Part | Shows |
|---|---|
| `folder` | where you are, with `~` for the home folder |
| `branch` | the git branch, inside a repository; seven letters of the commit when no branch is checked out |
| `exit-code` | how the last command failed, when it did |
| `time` | the hour and the minute, where this app runs |
| `text: words` | the words themselves; as many of these as you like (`$` is `#` for root) |

Inside a part, `color` names one of the terminal's colours, a token of the
theme: `color-terminal-red`, `color-terminal-bright-blue`. Another theme
gives it another colour at once, in a terminal that is open too. Without
one the part has the colour of all other text.

Yours goes in `state/prompt.md`, written the same way, and is used in place
of this one: copy it, and change, move or remove a part. A terminal takes
its prompt when it opens, so open a new one to see it.

## prompt
- folder
  - color: color-terminal-cyan
- branch
  - color: color-terminal-green
- exit-code
  - color: color-terminal-red
- text: ⇒
  - color: color-terminal-magenta
