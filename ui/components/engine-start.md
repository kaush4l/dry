One engine to start an instance of: a small button with its name. Resting
the pointer on it says what the engine is for. The new instance works in
a new folder of its own, and waits among the instances for its first
words.

## layout
- tooltip: {about}
  - button.small: + New {name}
    - call: start-instance
      - engine: {id}
