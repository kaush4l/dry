models.about-program

## endpoint
- api: command
- program: codex
- arguments: exec --sandbox read-only --ephemeral --ignore-user-config --ignore-rules --skip-git-repo-check --color never --disable shell_tool -
- picture: --image={file}
- left: models.left-codex

<!-- Read from the help of 0.177.4. Its sandbox is what holds it: with its shell and nine more of its features disabled, its own list still showed one that runs commands. On 2026-12-24 it was shown one picture and said what was in it. -->
