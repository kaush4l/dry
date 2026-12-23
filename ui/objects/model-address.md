The box that asks a server which models it has: its address, up to the
version, and the name of the environment variable that holds its key when
it wants one. `about` says what was looked at last.

## data
- about: text
- address: text, optional
  - hint: http://127.0.0.1:1234/v1
- key: text, optional
  - hint: The variable that holds the key, such as OPENAI_API_KEY

## source
- app
