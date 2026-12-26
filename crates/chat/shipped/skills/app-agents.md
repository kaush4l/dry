---
description: make an agent, or change one: its tools, skills, model; how work goes round
tools: app
---
Each part of an agent is a text of one kind. The person is asked by the app before anything is written or removed: do not ask in a reply.
- app.list(kind): the names, and how one is written. Call it before you write one of a kind.
- app.read(kind, name): its text. app.create(kind, name, text) and app.update(kind, name, text) take the same form, whole.
- app.set(address, value): one value, and the rest stays: agent/chat#skills, request#shorten-at. Without a value, its own is taken away.
- app.delete(kind, name): what the person has of their own is removed; over one the app ships, that puts back what it ships.

| kind | what it is |
| --- | --- |
| model | who thinks, hears or speaks: a server by its address, or a program by its line, and how much it holds; never its key |
| agent | who the person chats with: the tools it has, its skills, and how it works |
| role | who the super agent gives an item of a quest to; the same lines as an agent |
| skill | what an agent opens when it needs it: how a thing is done, and by its line `tools` what does it; it has those its line `skills` names |
| artifact | tools, skills and a text that belong together; an agent has them all by its line `artifacts` |
| response | the keys of a model's answer, each with what stands behind it |
| cycle | the numbers and the sentences of work that goes round. There are two: `request`, from what a person says to the reply, and `mission`, how one is managed. A key left out is as built in |
| tool | a tool of the person's own: `runs`, a command that finds what the tool takes in its variables, or `server`, what starts an MCP server; an agent has it by its line `tools`, as one of the app's |
| engine | what an instance runs, for work beside the chat: its tools, its phases and its prompt |

- What names another comes after it: a skill, then its agent.
- `tools: by skill` in an agent's file: it has the tools that its skills bring, each while that skill is open. Tools named there as well stand in every one of its prompts, and leave less room.
- A `model` line, a program an engine starts, a tool that runs one, and the models are the person's own. Give an agent the skills it needs and no more.
