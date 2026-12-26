models.about-program

## endpoint
- api: command
- program: claude
- arguments: -p --tools "" --strict-mcp-config --safe-mode --no-session-persistence
- session: -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages --replay-user-messages --tools "" --setting-sources "" --strict-mcp-config --disable-slash-commands --permission-mode dontAsk --permission-prompts none --thinking-display summarized --model={model} --resume={id} --system-prompt-file {instructions} --mcp-config '{"mcpServers":{"dry":{"type":"http","url":"{address}","headers":{"Authorization":"Bearer ${DRY_TOOLS_KEY}"},"alwaysLoad":true}}}' --allowedTools mcp__dry
- own: -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages --replay-user-messages --permission-prompt-tool stdio --permission-mode={mode} --model={model} --resume={id} --append-system-prompt-file {instructions} --mcp-config '{"mcpServers":{"dry":{"type":"http","url":"{address}","headers":{"Authorization":"Bearer ${DRY_TOOLS_KEY}"}}}}' --allowedTools mcp__dry --disallowedTools AskUserQuestion
- modes: manual, acceptEdits, plan, auto
- screen: --resume {id}
- signed_in: auth status
- version: --version
- picture_says: @{file}
- without: CLAUDECODE CLAUDE_AGENT_* CLAUDE_PID CLAUDE_EFFORT CLAUDE_PREVIEW_* CLAUDE_CODE_ACCOUNT_* CLAUDE_CODE_CHILD_* CLAUDE_CODE_DESKTOP_* CLAUDE_CODE_DISABLE_* CLAUDE_CODE_EAGER_* CLAUDE_CODE_EMIT_* CLAUDE_CODE_ENABLE_* CLAUDE_CODE_ENTRYPOINT CLAUDE_CODE_EXECPATH CLAUDE_CODE_HOST_* CLAUDE_CODE_MESSAGING_* CLAUDE_CODE_ORGANIZATION_* CLAUDE_CODE_REPORT_* CLAUDE_CODE_SDK_* CLAUDE_CODE_SESSION_* CLAUDE_CODE_SIMPLE CLAUDE_CODE_STARTER_* CLAUDE_CODE_STARTUP_* CLAUDE_CODE_STOP_* CLAUDE_CODE_TERMINAL_* CLAUDE_CODE_USER_* ANTHROPIC_BASE_URL MCP_* AI_AGENT
- with: CLAUDE_CODE_RETRY_WATCHDOG=1 DISABLE_AUTOUPDATER=1
- left: models.left-claude

<!-- Read from the help of 2.1.356. Asked twice (2026-12-24, with `--model claude-sonnet-5-6`): the answer alone is on its output, a warning about the sign-in stood on its error output, and it ended with 0. It sends about 3,600 tokens of its own beside the prompt. How much it holds goes by the model the person set for it, so nothing is filled in here: with `--output-format json` its answer names that (`contextWindow`, 1,000,000 for that model). Shown a picture by the name of its file (2026-12-24): it said what was in it. Held open with the app's tools alone (`session`, 2026-12-25): none of its own is there, nor any setting, hook, skill or server of the person's; a line said to it in the middle of a call is read after that call; an interrupt is answered at once and it goes on; `--resume` finds a session again only from the folder it was in; when its input ends it ends by itself. The variables taken out are those by which one that was started from inside another takes over its settings (none that a sign-in may stand in); the ones given make it wait where the plan is used up, and ask again by itself, and not change itself under a session. With its own tools (`own`, 2026-12-25): what it asks leave for comes as a `control_request` on its output and is answered on its input, without a limit of time; words said while it works are read after the call it is at. Its mode that asks nothing at all is not among `modes`, and dry refuses it by name. -->
