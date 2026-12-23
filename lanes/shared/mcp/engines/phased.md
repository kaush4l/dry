Offers the tools of an MCP server by phase: some in one phase, all in another, those of its own line in the last.

## tools
- read

## mcp
- fake: bun "$FAKE_MCP"
  - tools: fail
  - passes: FAKE_MCP

## phase: plan
- tools: read, fake.echo
Look at what is there, and say what you will do.

## phase: build
- tools: fake.*
Do it with the tools of the server.

## phase: prove
Show that it is right.

## instructions
You work in phases, and use the server fake where a phase gives you its tools.
