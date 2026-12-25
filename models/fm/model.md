models.about-fm

## endpoint
- title: models.fm
- api: command
- program: fm
- arguments: respond --no-stream --greedy --model system
- picture: --image {file}
- count: count-tokens --quiet
- check: models
- check_says: ✓ system
- leaves: nothing
- holds: 8192
- max_tokens: 2048
- at_once: 1

<!-- It holds 8,192 tokens in all, the prompt and the answer together: 7,950 went in, 8,130 were refused (macOS 27.3, 2026-12-24). It has no argument for the length of an answer, so `max_tokens` is only kept free. Longer than the two together, it ends with 1 and says that "the session's transcript exceeded the model's context size". `fm models` ends with 1 even where `system` is there, since another of its models is not: the line is read. Shown a picture (2026-12-24) it said what was in it. -->
