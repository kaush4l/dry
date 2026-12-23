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
- page-title
- session-terminal: session
  - empty: No instance is open
    - about: Make one, or open one from the list.

## right
- session-place: session-place
- row
  - session-kind: session-kinds
    - empty: No other instance can be made on this device.
- label.heading: Instances
- session-line: sessions
  - empty: None yet
