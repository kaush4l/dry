What this device brings: its own recogniser and its own voices, or the browser's.

## model
- name: This device
- role: listen, speak
- runs: system

## parameter
- key: away
- role: listen
- only: page
- name: Sound may leave this device
- about: Some browsers send what you say to their maker to turn it into words; the chat asks you before the first time
- kind: switch
- default: off

## parameter
- key: voice
- role: speak
- name: Voice
- about: Who reads replies aloud, of the voices on this device
- kind: voice

## parameter
- key: speed
- role: speak
- name: Speed
- about: 1 is the voice's own
- kind: number
- least: 0.5
- most: 2
- step: 0.25
- default: 1
- unit: times
