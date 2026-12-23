Uses only the tools its file names, of two MCP servers that have tools of the same name.

## tools
- read

## mcp
- fake: bun "$FAKE_MCP"
  - tools: echo, who
  - passes: FAKE_MCP
- other: bun "$FAKE_MCP" --name other
  - tools: echo, who
  - passes: FAKE_MCP

## instructions
You use the tools of the servers fake and other when the work needs them.
