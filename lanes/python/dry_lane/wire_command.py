"""A program on this machine is the model (CONTRACT section 16.5): it is given the prompt as text, its output is the answer.

It has tools of its own and takes no orders about ours, so no tool is offered and every answer is words.
"""

import asyncio
import contextlib

from .domain import Prompt, Replied
from .engine_files import Endpoint
from .errors import ModelFailure
from .prompts import FAILED, apart
from .values import first


def program_text(prompt: Prompt) -> str:
    """The system text, then a block for each turn, then the artifacts; blocks are told apart by a blank line."""
    messages, artifacts = apart(prompt)
    tool_names = {call.id: call.name for message in messages for call in message.calls}
    blocks = [prompt.system.strip()]
    for message in messages:
        if message.role == "user":
            blocks.append(f"Person: {message.content}")
        elif message.role == "assistant":
            if message.content:
                blocks.append(f"You: {message.content}")
        else:
            blocks.append(f"Tool {tool_names.get(message.call_id or '', '')}: {message.content.removeprefix(FAILED)}")
    if artifacts:
        blocks.append(artifacts)
    return "\n\n".join(blocks)


async def ask(endpoint: Endpoint, prompt: Prompt) -> Replied:
    """Run the program with the lane's environment and folder, wait as long as it runs, read what it wrote."""
    command = endpoint.command.strip()
    try:
        process = await asyncio.create_subprocess_shell(
            command, stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.PIPE
        )
    except OSError as why:
        raise ModelFailure(f"`{command}` could not be started: {why}.") from None
    try:
        out, err = await process.communicate(program_text(prompt).encode())  # writes and reads at the same time
    except asyncio.CancelledError:  # a stop: kill the shell that was started
        with contextlib.suppress(ProcessLookupError):
            process.kill()
        await process.wait()
        raise
    if process.returncode != 0:
        how = f"exit {process.returncode}" if process.returncode and process.returncode > 0 else "a signal"
        why = first(err.decode("utf-8", errors="replace"), 600) or "it wrote no reason."
        raise ModelFailure(f"`{command}` ended with {how}: {why}")
    words = out.decode("utf-8", errors="replace").strip()
    return Replied(kind="replied", words=words, thought="", calls=[], used=None)
