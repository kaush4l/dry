---
description: a piece in the chat that changes in place: a score, a quiz, a timer
tools: live
---
A piece is made of the same elements as a reply: the skill elements has them all. Show it once with live.show, then change it in its place with live.set or live.update; do not show it anew. What stands in it now, with what the person has set, is under # Open.
```
live.show(quiz, <<<
- card: Question 1 of 3
  - label: What is the capital of Peru?
  - radio: Answer
    - option: Lima
    - option: Cusco
  - button: Check
    - say: {Answer} for question 1
>>>)
```
