models.about-program

## endpoint
- api: command
- program: claude
- arguments: -p --tools "" --strict-mcp-config --safe-mode --no-session-persistence
- picture_says: @{file}
- left: models.left-claude

<!-- Read from the help of 2.1.356. Asked twice (2026-12-24, with `--model claude-sonnet-5-6`): the answer alone is on its output, a warning about the sign-in stood on its error output, and it ended with 0. It sends about 3,600 tokens of its own beside the prompt. How much it holds goes by the model the person set for it, so nothing is filled in here: with `--output-format json` its answer names that (`contextWindow`, 1,000,000 for that model). Shown a picture by the name of its file (2026-12-24): it said what was in it. -->
