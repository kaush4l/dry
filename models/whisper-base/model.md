Hears about a hundred languages, English and Spanish among them. It can write words nobody said when it hears silence.

## model
- name: Whisper base
- role: listen
- runs: here
- format: onnx
- shape: whisper
- languages: en, es, fr, de, it, pt
- licence: Apache-2.0
- memory: 600 MB
- gpu: no
- not-in-a-page: voice.slow-to-hear
- from: https://huggingface.co/onnx-community/whisper-base/resolve/27a07b4b52b3a4c5886134bb4320e93e1a4bbc7c/

## parameter
- key: quiet
- name: Pause
- about: How long you are quiet before what you said is turned into words
- kind: number
- least: 0.3
- most: 2
- step: 0.1
- default: 0.6
- unit: seconds

## parameter
- key: loudness
- name: Counts as speech
- about: How loud you are at least; what is quieter is never listened to
- kind: number
- least: 0.05
- most: 0.7
- step: 0.05
- default: 0.25

## file
- part: encoder
- path: onnx/encoder_model_int8.onnx
- size: 23201297
- sha256: ca6177401f86a2c6b4dc5f7fc02fbca680678906bd0c22f6d89f0b80f124253f

## file
- part: decoder
- path: onnx/decoder_model_merged_int8.onnx
- size: 53693315
- sha256: fa3ef9902734ce5ae6f9ef2bdb2ba9a6c4b5785b09f4f420ce036573dc9d090b

## file
- part: words
- path: vocab.json
- size: 1036584
- sha256: 50d6a919f0a0601d56a04eb583c780d18553aa388254ba3158eb6a00f13e2c1a
