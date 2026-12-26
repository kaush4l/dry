What can be set of every server that thinks. It is no model itself: each file of the person's own with an address
(`models/<name>.md`) has these, with what its lines say in place of the defaults.

## parameter
- key: temperature
- behind: more
- name: models.set-temperature
- about: models.about-temperature
- kind: number
- least: 0
- most: 2
- step: 0.1

## parameter
- key: max-tokens
- behind: more
- name: models.set-longest-answer
- about: models.about-longest-answer
- kind: number
- least: 256
- most: 65536
- step: 1024
- default: 8192
- unit: tokens

## parameter
- key: context
- behind: more
- name: models.set-holds
- about: models.about-holds
- kind: number
- least: 1024
- most: 4194304
- step: 1024
- unit: tokens

## parameter
- key: reasoning
- name: models.set-reasoning
- about: models.about-reasoning
- kind: one-of
- choices: none, low, medium, high, xhigh
- default: none

## parameter
- key: calls
- behind: more
- name: models.set-calls
- about: models.about-calls
- kind: one-of
- choices: words, tools
- default: words

## parameter
- key: at-once
- behind: more
- name: models.set-at-once
- about: models.about-at-once
- kind: number
- least: 1
- most: 16
- step: 1

## parameter
- key: quests
- name: models.set-quests
- about: models.about-quests
- kind: switch
- default: off
