Names an MCP server that never answers.

## tools
- read

## mcp
- quiet: bun "$FAKE_MCP" --name quiet --mute
  - tools: *
  - passes: FAKE_MCP

## instructions
You use the tools of the server quiet when the work needs them.
