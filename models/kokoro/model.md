Reads aloud, in English and Spanish.

## model
- name: Kokoro
- role: speak
- runs: here
- format: onnx
- shape: kokoro
- languages: en, es
- licence: Apache-2.0
- memory: 1100 MB
- gpu: helps
- not-in-a-page: voice.slow-to-speak
- from: https://huggingface.co/robertknight/kokoro-onnx/resolve/09b93dc3dfafca047deddfe940c752178ac9fbd0/

## parameter
- key: voice
- name: Voice
- about: Who reads replies aloud; each knows one language
- kind: voice

## parameter
- key: speed
- name: Speed
- about: 1 is the voice's own; the pitch stays
- kind: number
- least: 0.5
- most: 2
- step: 0.25
- default: 1
- unit: times

## file
- part: voice-maker
- path: kokoro.onnx
- size: 340639505
- sha256: 763aa65b6eb5b1d54890a778d269fd03791e95cafe52f02ff5b905e814d2f375

## file
- part: voice
- name: Heart
- language: en-US
- from: https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/1939ad2a8e416c0acfeecc08a694d14ef25f2231/
- path: voices/af_heart.bin
- size: 522240
- sha256: d583ccff3cdca2f7fae535cb998ac07e9fcb90f09737b9a41fa2734ec44a8f0b

## file
- part: voice
- name: Dora
- language: es-ES
- from: https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/1939ad2a8e416c0acfeecc08a694d14ef25f2231/
- path: voices/ef_dora.bin
- size: 522240
- sha256: f66ec66bd295acb18372e37008533a9a3228483ccd294e7538d5d9294ac9a532

## file
- part: phonemes
- language: en
- licence: Apache-2.0
- from: https://raw.githubusercontent.com/hexgrad/misaki/fba1236595f2d2bf21d414ba6e57d25256afada3/
- path: misaki/data/us_gold.json
- size: 3000469
- sha256: dc414872a49a28ae6c141463d502fd945f3b2fde040484fdc47d00cc4612686f
