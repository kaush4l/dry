The scripted model the conformance check uses, as a program on this machine (what `claude -p` is to the app). It is run from a lane's own folder (java/, python/ or bun/), so the path goes up one. It answers in words alone.

## endpoint
- api: command
- command: bun ../conformance/fake-command.ts
- max_tokens: 4096
- holds: 100000
