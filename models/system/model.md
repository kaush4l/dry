models.about-device

## model
- name: models.device
- role: listen, speak
- runs: system

## parameter
- key: away
- role: listen
- only: page
- name: models.set-away
- about: models.about-away
- kind: switch
- default: off

## parameter
- key: voice
- role: speak
- name: models.set-voice
- about: models.about-voice
- kind: voice

## parameter
- key: speed
- role: speak
- name: models.set-speed
- about: models.about-speed
- kind: number
- least: 0.5
- most: 2
- step: 0.25
- default: 1
- unit: models.times
