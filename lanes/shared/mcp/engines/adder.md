Uses every tool of one MCP server, the test server fake.

## tools
- read

## mcp
- fake: bun "$FAKE_MCP" --pages
  - tools: *
  - passes: FAKE_MCP, FAKE_SECRET

## instructions
You use the tools of the server fake when the work needs them.
