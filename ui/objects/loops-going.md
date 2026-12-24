Each quest that is not done, in the order they were given: its short name, who
does what in it now and for how long (`doing`), and how it stands (`state`, one
of the five words of `status-line`). `steps` is its flow, as the element `flow`
takes it, and `rounds` says of work that goes round by round how far its number
is. `off` is a sign, and `off-why` the fact, while something was off with
the item that is worked on; `note` says that a model was asked in place of
another, or that the work takes long.

## data
- quest: text
- name: text
- doing: text, optional
- state: text
- steps: text, optional
- off: text, optional
- off-why: text, optional
- note: text, optional
- rounds: text, optional

## source
- app
