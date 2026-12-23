#!/usr/bin/env python3
"""A small MCP server for dry's tests: JSON-RPC 2.0 on stdin and stdout,
one message a line. The standard library only.

    python3 mcp_calc.py [--pid-file PATH] [--banner]

Tools:
    add {a, b}    the sum
    echo {text}   the text, back
    fail {}       always fails: a result with isError
    die {}        the server exits in the middle of the call, with code 3
    env {name}    the value of an environment variable, or "(not set)"

--pid-file PATH   write this process's id to PATH before anything else
--banner          write a line that is no JSON to stdout first, as some
                  servers do
"""
import json
import os
import sys

VERSIONS = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"]

NUMBER = {"type": "number"}
TOOLS = [
    {"name": "add", "description": "Adds two numbers and gives back their sum.",
     "inputSchema": {"type": "object", "properties": {"a": dict(NUMBER, description="The first number"), "b": dict(NUMBER, description="The second number")}, "required": ["a", "b"]}},
    {"name": "echo", "description": "Gives back the text it was given.",
     "inputSchema": {"type": "object", "properties": {"text": {"type": "string", "description": "The text to give back"}}, "required": ["text"]}},
    {"name": "fail", "description": "Always fails.", "inputSchema": {"type": "object", "properties": {}}},
    {"name": "die", "description": "Ends the server in the middle of the call.", "inputSchema": {"type": "object", "properties": {}}},
    {"name": "env", "description": "Gives back the value of one environment variable of the server.",
     "inputSchema": {"type": "object", "properties": {"name": {"type": "string", "description": "The variable's name"}}, "required": ["name"]}},
]


def say(message):
    sys.stdout.write(json.dumps(message, separators=(",", ":")) + "\n")
    sys.stdout.flush()


def text(words, failed=False):
    return {"content": [{"type": "text", "text": words}], "isError": failed}


def number(value):
    """A sum without a trailing .0 when it is whole."""
    return str(int(value)) if float(value).is_integer() else str(value)


def call(name, given):
    if name == "add":
        return text(number(given["a"] + given["b"]))
    if name == "echo":
        return text(given.get("text", ""))
    if name == "fail":
        return text("fail: this tool always fails.", failed=True)
    if name == "env":
        return text(os.environ.get(given.get("name", ""), "(not set)"))
    if name == "die":
        sys.stderr.write("calc: asked to die, so it does\n")
        sys.stderr.flush()
        os._exit(3)
    return None


def main():
    arguments = sys.argv[1:]
    if "--pid-file" in arguments:
        with open(arguments[arguments.index("--pid-file") + 1], "w") as file:
            file.write(str(os.getpid()) + "\n")
    if "--banner" in arguments:
        sys.stdout.write("calc: a test server, listening on its input\n")
        sys.stdout.flush()
    for line in sys.stdin:
        try:
            message = json.loads(line)
        except ValueError:
            say({"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": "Parse error"}})
            continue
        if "id" not in message or "method" not in message:
            continue
        ident, method, params = message["id"], message["method"], message.get("params") or {}
        if method == "initialize":
            asked = params.get("protocolVersion")
            version = asked if asked in VERSIONS else VERSIONS[0]
            result = {"protocolVersion": version, "capabilities": {"tools": {}}, "serverInfo": {"name": "calc", "version": "1"}}
        elif method == "ping":
            result = {}
        elif method == "tools/list":
            result = {"tools": TOOLS}
        elif method == "tools/call":
            try:
                result = call(params.get("name"), params.get("arguments") or {})
            except (KeyError, TypeError) as problem:
                result = text("%s: a value is missing or of the wrong kind (%s)." % (params.get("name"), problem), failed=True)
            if result is None:
                say({"jsonrpc": "2.0", "id": ident, "error": {"code": -32602, "message": "Unknown tool: %s" % params.get("name")}})
                continue
        else:
            say({"jsonrpc": "2.0", "id": ident, "error": {"code": -32601, "message": "Method not found: %s" % method}})
            continue
        say({"jsonrpc": "2.0", "id": ident, "result": result})


if __name__ == "__main__":
    main()
