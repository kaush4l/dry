Names an MCP server that writes a line that is no JSON before its first answer.

## tools
- read

## mcp
- noisy: bun "$FAKE_MCP" --name noisy --banner
  - tools: echo
  - passes: FAKE_MCP

## instructions
You use the tools of the server noisy when the work needs them.
