A tool call that waits for the person's yes or no: what it would do, where,
and the two answers.

## layout
- card: {title}
  - label: {asks}
  - row
    - button.primary.small: {yes}
      - call: answer-instance
        - id: {id}
        - answer: yes
        - call: {call}
    - button.quiet.small: {question-card.no}
      - call: answer-instance
        - id: {id}
        - answer: no
        - call: {call}
