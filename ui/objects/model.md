A model the instances may ask, kept as an endpoint file: the name an
instance asks it by, the address of a server that speaks the chat API, and
the model's own name there. With `holds`, a run is shortened before it is
too long for the model. `about` says where it is kept.

## data
- about: text
- name: text, optional
  - hint: local
- address: text, optional
  - hint: http://127.0.0.1:1234/v1
- model: text, optional
  - hint: the-models-name
- holds: text, optional
  - hint: The most tokens it reads at once, such as 131072

## source
- app
