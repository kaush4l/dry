The scripted model the conformance check uses, spoken to as the Anthropic Messages API. It answers the same words every time, as mock.md does. The key is read from DRY_MOCK_KEY, which `./lanes.sh check` sets.

## endpoint
- api: messages
- address: http://127.0.0.1:8090/v1
- model: mock
- key: DRY_MOCK_KEY
- max_tokens: 4096
- holds: 100000
