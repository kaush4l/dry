The instance open on its page, when one is: its name, what it is doing,
where its files are, and the box for what to tell it next. `stop`,
`retry` and `shorten` hold a button's words while that button can be used, and nothing
otherwise, so the button shows only then. `phase` says where its run is in
its engine's phases, and is there only for an engine that has phases.

## data
- name: text
- doing: text
- phase: text, optional
- folder: text
- message: text, optional
  - hint: What it should do next
- asks: text, optional
- used: text, optional
- stop: text, optional
- retry: text, optional
- shorten: text, optional

## source
- app
