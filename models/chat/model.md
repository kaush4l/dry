The server you connected on the chat's page. Its answers are set there too.

<!-- What is set here is offered for each endpoint file of your own (`models/<name>.md`) too. -->

## model
- name: The chat's server
- role: think
- runs: server
- set-at: chat

## parameter
- key: temperature
- name: Temperature
- about: 0 gives nearly the same answer each time, higher more surprising ones; left alone, the server's own
- kind: number
- least: 0
- most: 2
- step: 0.1

## parameter
- key: max-tokens
- name: Longest answer
- about: Where an answer is cut off
- kind: number
- least: 256
- most: 65536
- step: 1024
- default: 8192
- unit: tokens

## parameter
- key: context
- name: Context
- about: How much the model can have in front of it at once
- kind: one-of
- choices: 32K, 64K, 128K, 256K, 1M
- default: 64K

## parameter
- key: reasoning
- name: Reasoning
- about: How long it thinks before it answers, where the model can; with none it is not told
- kind: one-of
- choices: none, low, medium, high, xhigh
- default: none

## parameter
- key: at-once
- name: Answers at once
- about: How many requests its server is sent at the same time; the rest wait in line, your words first. Left alone, 1 on this computer and 4 elsewhere
- kind: number
- least: 1
- most: 16
- step: 1

## parameter
- key: quests
- name: The super agent may use it
- about: It may pick this model for a piece of work; what the work needs is sent there then
- kind: switch
- default: off
