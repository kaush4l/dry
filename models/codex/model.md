models.about-program

## endpoint
- api: command
- program: codex
- arguments: exec --sandbox read-only --ephemeral --ignore-user-config --ignore-rules --skip-git-repo-check --color never --disable shell_tool -
- left: models.left-codex

<!-- Read from the help of 0.177.4; it was never given a prompt from here. Its sandbox is what holds it: with its shell and nine more of its features disabled, its own list still showed one that runs commands. -->
