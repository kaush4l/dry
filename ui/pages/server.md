The server: Linux machines that run inside this app, called instances. One
button makes a new one, boots it, and shows its terminal here to type
commands in. The chat's agent works in the same instance as the person:
a file it writes there is listed by `ls` in the terminal, and a script it
runs can be run again by hand.

What an instance keeps is on a disk of its own, so it is there at its next
start. Its terminal fills the page; the right column makes a new one and
lists those there are, each with what it uses and the buttons that open,
stop and remove it. On a computer a terminal of the computer itself can be
started here too (`session-kinds`).

## content
- page-title: {server.about}
- session-terminal: session
  - empty: {server.none-open}
    - about: {server.open-one}

## right
- session-place: session-place
- row
  - session-kind: session-kinds
    - empty: {server.no-kinds}
- label.heading: {server.instances}
- session-line: sessions
  - empty: {server.no-instances}
