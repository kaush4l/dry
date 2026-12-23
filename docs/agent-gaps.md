# What other agent apps have that dry does not

2026-12-22. Read against commit 6a7807e. No code was changed.

Three parts: the features the other apps repeat, the six things to close before publishing, and
the life cycles as the code has them, with the places where they are muddled. How each thing was
checked, and the sources, are at the end.

**The answer in short.** Most of the repeated features are in dry, or are being built today. What
stops a stranger is earlier than any of them: the hosted page has no field for a key, so it can use
no hosted model; its error for a missing model is a stack trace; and two agent engines with
separate model settings sit side by side. Fix those before adding features.

## 1. The features they repeat

Who: **H** Hermes Agent, **O** Orca, **T** T3 Code, **B** bolt.diy, **CC** Claude Code, **CX**
Codex, **OC** OpenCode, **CU** Cursor. A letter means its documents or bundled source show it. A
missing letter means "not seen in what was read", not "does not have it". Orca and T3 Code run other
companies' agents, so some of theirs comes from the agent they run.

dry: **yes**, **partly**, **no**, or **coming** (being built now, or decided for later).
**A** is the engine behind Chat and Agents (`crates/engine`, `crates/chat`). **B-side** is the one
behind Home (`crates/core/src/engine`, `crates/app/src/instances`).

Size: **S** one or two files, **M** several files in one or two crates, **L** a new part across crates.

| # | Feature | Who | dry | What the gap costs a person | Size | Fits dry's rules |
|---|---|---|---|---|---|---|
| | **Models** | | | | | |
| 1 | Any provider, with your own key | H B CC CX OC CU | **no** in a browser: `inference/local.rs` sends no key; `web/fetch.rs` refuses one. B-side on the Mac: yes, from an environment variable | Without a local model, nothing works | M | Yes: address, kind of API, key; no brand list |
| 2 | Setup that leads to a working model | H T OC CX | **no**: `app/src/chat.rs` tries one local address and reports failure in small text | The visitor leaves | M | Yes |
| 3 | Pick a model for each agent | all | **yes**: `agent.md` `model:`; B-side "change model" | – | – | Yes |
| 4 | Answer appears as it is written | H O T B CC CX OC CU | A: **no**, reads the whole reply; B-side: yes (`Growing`) | A slow model looks broken | M | Yes |
| 5 | Tokens and cost shown | H O T CC CX OC | A: **partly**, prompt length only; B-side: tokens | With a paid key, no idea what is spent | S | Yes: tokens as reported; a price only if the person writes it in the model's file |
| | **Steering a request** | | | | | |
| 6 | Stop at any moment | H O T B CC CX OC CU | **partly**: `react.rs` stops before a step and during a model call, not during a tool | A command runs on for up to 600 s after Stop | S | Yes |
| 7 | Say something while it works: wait in line, or redirect | H T CC CX CU | **no**: `Page::send` and `say` return without a word | Words and button presses are silently lost | M | Yes |
| 8 | Try again; edit the last message; undo | H T B CC OC CU | A: **no**; B-side: Again | One failure means typing it all again | M | Yes |
| 9 | Several chats per agent; name, search, resume | H O T B CC CX OC CU | **no**: one history per agent, only Clear | A new subject destroys the old one | M | Yes: a folder per chat |
| 10 | Ask before acting, with modes | H O T B CC CX OC CU | **partly**: `Asking` for app writes; commands in the sealed machine are not asked about; no modes | Little today, as the machine has no network. More once MCP servers arrive | M | Yes: a key in `agent.md` |
| 11 | The agent asks a question with choices | H T CC CX OC | **partly**: a reply can draw `radio` and `button` (`genui.rs`), but that ends the request | The work stops to ask | S | Yes, with no new tool: use the reply |
| | **Long work** | | | | | |
| 12 | A plan or checklist the person sees | H O T CC CX OC CU | **yes**: `plan.rs`, phases; the person cannot tick or move one | Seen, not steered | S | Yes |
| 13 | Older messages summed up when full | H CC CX OC CU | **coming**: `compact.rs`, at 80% | – | – | Yes |
| 14 | Memory across chats | H O CC CX CU | **yes**: `memory.rs`, two notes | – | – | Yes |
| 15 | Skills opened when needed | H O T CC CX OC CU | **yes**; the three kinds are **coming** | – | – | Yes |
| 16 | Helpers and teams | H O T CC CX OC CU | **coming**: `team:` in `agent.md` | – | – | Yes, as a skill |
| 17 | More than one agent working at once | H O T CC CX OC CU | A: **no**, one request for the whole page (`Running`); B-side: yes | One long job blocks every agent; teams need this | M | Yes |
| 18 | Work on a schedule or an event | H O T CC CX | **no** | Nothing happens unless asked | L | Yes on the Mac. A closed page runs nothing, and must say so |
| | **Code** | | | | | |
| 19 | Files and terminal | all | **yes**: `sessions/work.rs`, `files`, `terminal` | – | – | Yes |
| 20 | Commands that keep running | H O T B CC CX OC CU | **coming** | A server cannot be left up | – | Yes |
| 21 | Preview beside the chat | H O T B CC CX CU | **coming** | – | – | Yes; must be boxed in, see 2.1 |
| 22 | Point at a thing in the preview and say "change this" | H O T B CU | **no** | "The blue button at the left" in words | M | Yes, after the preview |
| 23 | The agent looks at the result before saying "done" | H O T CC CX CU | **partly**: `app` and `screen` see dry itself; a built page is not seen | "Done" that is not | M | Yes: one look, given to `screen` |
| 24 | Edit files yourself | O T B CU | **coming** | – | – | Yes |
| 25 | See what changed, and comment on a line | O T B CC CX OC CU | A: **no**; B-side: diffs | The person must trust or reread | M | Yes: reuse `core/src/diff` |
| 26 | Go back to an earlier state of the files | H B CC OC CU | **no** | One bad edit costs the project | M | Yes: a copy per request |
| 27 | Git, branches, pull requests | O T B CC CX OC CU | **no** in the browser | Cannot join existing work | L | Not in a browser: the machine has no network. Zip in and out instead |
| 28 | Bring in a project | O T B CC CX OC CU | **no** in the browser | Only new projects | S | Yes: zip or folder picker |
| 29 | Take the project out | O T B | **coming**: zip | – | – | Yes |
| 30 | Install packages | all | **no**: no network in the machine; Python only | Most web projects cannot be built | L | An honest limit: say it on the page |
| 31 | Put the result online | B | **no** | One more step elsewhere | M | Later: the zip is enough |
| 32 | Starter projects and example requests | B H | **no** | An empty box and no idea what to type | S | Yes: Markdown |
| | **Around it** | | | | | |
| 33 | Give it a picture or file | H O T B CC CX OC CU | **no** in Chat | No "make it look like this" | M | Yes; only for models that take pictures |
| 34 | MCP servers | H O T B CC CX OC CU | B-side on the Mac: yes; A: **no**; in instances: **coming** | No outside tools | – | Yes, behind one part |
| 35 | Search or read the web | H B CC CX OC CU | **no** in the browser | Works from what the model remembers | M | A page cannot read most sites (CORS); Mac only, or a service the person names |
| 36 | Watch and steer from a phone | H O T CC CX | B-side: yes; A: **no** | The main chat is not on the phone | M | Yes, once there is one engine |
| 37 | Told when it needs you or is done | H O T CC CX CU | **partly**: `running.rs` lists it; Chat's requests are missing | The person must keep looking | S | Yes |
| 38 | Speak instead of type | H O T B CX CU | **no** | Convenience | M | Later |
| 39 | Replies that are more than text | H T CX CU | **yes**: `genui.rs`, 15 elements; live pieces **coming** | – | – | Yes |

Two rows are worth more than their size suggests: **26** (going back) and **9** (more than one
chat). Both guard against losing work. They come next after the short list.

Not worth copying now: plugin shops, chat-app gateways, voice, deploy buttons, team kanban boards.

## 2. The six to close before publishing

Judged as a first visitor to the https page with no model on their computer.

**What that visitor gets today.** A clock, three zeros, "Server: None yet" and a cat. Nothing says
what dry is or that it needs a model. They open Chat, which at once calls `http://127.0.0.1:8873`; in
Chrome that brings up a permission question before a word of explanation. They type, press Send, and
get `JsValue(TypeError: Failed to fetch …)` with some twenty lines of wasm addresses. "Model and
server" offers one model by name, asks "Is oMLX running?", and has no field for a key.

**Can they connect a model at all?**

| From the https page to | Today | What the browser allows |
|---|---|---|
| A hosted API with their key | **No**: nowhere to put a key | **Yes.** OpenAI, OpenRouter, Groq, Mistral, Gemini (OpenAI-style address), DeepSeek, xAI and Together all allow a page to send `authorization`. Anthropic does if the header `anthropic-dangerous-direct-browser-access: true` is sent |
| A model on this computer, Chrome 142+ | Works if the person allows it **and** the server sends CORS headers | Tested: no mixed-content block for `http://127.0.0.1`; the permission `loopback-network` is needed |
| The same, Firefox | Should work | Allowed; the permission question is being brought in |
| The same, Safari | **No** | Blocked as mixed content. Safari needs a hosted API, or the Mac app |
| A model on another computer, plain http | No in most browsers | Chrome can allow it with a permission; the others block it |

When it fails, the page gets the same `TypeError` for "not running", "no CORS" and "not allowed".
Only asking the browser about the permission separates the last one.

### 2.1 A model can be connected from the page (M)

- `crates/chat/src/lib.rs` `Settings` gains `api` (`chat` or `messages`) and says whether a key is
  set. The key itself is never in it: not in `settings.md`, an agent, the prompt, the log or the zip.
- The key is held in memory. "Keep it in this browser" is a choice, with one sentence: any script on
  this site's address can read it. On `<name>.github.io` **all of that person's project pages share
  one address and its storage**, so publish on a domain of its own before offering "keep".
- `inference/local.rs` sends `Authorization: Bearer`, or `x-api-key` with Anthropic's header. A key goes
  only over https or to this computer: that rule exists already (`may_carry_a_key`,
  `crates/agent/src/transport.rs`); share it. Redirects are refused when a key is sent.
- Send `chat_template_kwargs` only when reasoning is set, and allow "not set" for it and for
  `temperature`. Show the server's own error text, not only its number.
- Without `/tokenize`, length is guessed; `compact.rs` (coming) already does this. Better: use the
  `usage` in the last reply.
- The preview must be an `iframe` with `sandbox` and **without** `allow-same-origin`. Otherwise code a
  model wrote can read the key and every chat.

### 2.2 A first screen that explains itself (M)

- Open on Chat, or a start page `ui/pages/start.md`: one sentence on what dry is; one card, "Connect
  a model", with two ways, *a hosted API with your key* and *a model on this computer*; three example requests.
- Nothing is asked of the network before a press: `look_for_models` and `preview` in
  `app/src/chat.rs` wait until a model was connected once.
- "On this computer" says beforehand that the browser will ask, and what to turn on in the server
  (CORS for this page's address). In Safari it says it cannot work there.
- Failure is one of four sentences: not allowed (from the permission), not reached or CORS (they
  cannot be told apart, so say both), refused (401/403, with the server's words), no such model.
  `not_reached` in `web/fetch.rs` is the start of this. No `{e:?}` on a page.
- With no model there is still something to use: the terminal and files work alone. Say so. A recorded
  run, marked as recorded, can show the rest (`inference/scripted.rs` can play one).

### 2.3 One engine on show, one list of models (S to hide, L to join)

- For tomorrow: leave Home, `instance`, `workspace` and Settings → Models out of the hosted page's
  lists and search. They need a key from an environment variable, which a page does not have.
- Then join. Keep A's agent folders, phases and skills. Take B-side's wires, streaming, token use, MCP
  client and remote steering, as an implementation of A's `Inference` trait. One `models/{name}.md` for both.
- Until then the two `builder`s must not both be visible.

### 2.4 A request that can be seen and steered (M)

- One enum, `RequestState`, in `crates/engine`, replaces the scattered fields of `Page` (section 3.1).
- How a request ended is kept in the history, so a reload shows it; `Error::Stopped` is split in three.
- `Stop` reaches a running command: `react.rs::act` waits with `stop.or_stopped`, and
  `unkernel/tools.js::work` already has the kill it needs.
- **Try again** on any request that did not end in a reply. Words typed or pressed while it works
  wait in a visible line and go at the next step. Today they vanish.
- Streaming next. Because an answer is `think`/`act` text, show "thinking" and the tool's name as
  they arrive, and draw the reply when it is whole.

### 2.5 What the browser can do, said first; work that is not lost (M)

- `index.html`: words and a progress line while 21 MB load; today it is a blank colour.
- Before starting: WebGPU or WebGL for the page; JSPI for the Linux machine (Chrome 137+, Firefox
  153+, Safari 27+). Without JSPI the chat works and only the machine is off, with the reason.
  `unkernel` has `checkSupport()`; `unkernel/tools.js` never calls it.
- Chats are in localStorage, about 5 MB (`crates/chat/src/kept.rs`), and a full one is a failed write.
  Keep them where the rest of the app's data is (OPFS), and offer "Save everything as a file" and its opposite.
- One open tab owns the store. With the "one instance per browser" work, use the browser's lock
  (`navigator.locks`); the second tab says so and offers to take over.
- A reload ends the machine and the request. Ask before leaving while something runs.

### 2.6 What a public project must have (S)

- `README.md`: what it is, a picture, what runs where, how to connect a model, how to build it. There is none.
- `LICENSE`: the owner's choice; there is none, so nobody may use the code. The Linux kernel in it is
  GPL-2.0: say so, and link the exact source and build script (`scripts/kernel-web.sh`).
- Privacy, in plain words on the start page: what stays in this browser, and that messages and files the
  agent opens go to the model's server the person named.
- A page title and description, an icon (it is a 404 now), and the machine's limits: Python, no
  network, no packages.
- Remove from the shipped defaults the owner's own model name and port (`GLIMMER`, `OMLX`), and "Is oMLX running?".

**Order:** 2.1 and 2.2 together, then the hiding half of 2.3, then 2.6, 2.5, 2.4. The first three are what
make the page usable by a stranger. If time runs out, stop there and say what is missing.

## 3. The life cycles

Names in `code` are in the code today. ✋ marks where a person can steer. ⚠ marks a muddle.

### 3.1 A request (`crates/engine/src/react.rs`, `crates/app/src/chat.rs`)

```text
 typed ✋ ─► Quest set, kept in history (Role::Person)
              │
              ▼
        ┌─► build the prompt: every Live part is read afresh; summed up if 80% full (coming)
        │     │
        │     ▼
        │   ask the model ──unreadable answer──► sent back, up to `retries` times
        │     │
        │     ├─ act:   run the calls in order ──► results in history ──┐
        │     │            └─ a call may ask: Allow ✋ / Refuse ✋       │
        └─────┼─────────────────────────────────────────────────────────┘
              ├─ reply, but phases unfinished ──► held back once ──► round again
              ▼
            reply ──► shown                        Stop ✋ ─► stops before a step or in a model call
```

Today's state is spread over `running`, `asking`, `is_waking`, `is_following`, `problem`, `last`. ⚠ 1
Proposed, one enum and one line on the page for each:

```text
 Waiting ─► Asking the model ─► Working{tool} ─► … ─► Replied
                │                  │
                │                  └─► NeedsYou{question} ─► Working | Asking the model
                └─► StoppedByYou | Failed{why} | OutOfSteps ──Try again ✋──► Asking the model
```

B-side has nearly this already: `Doing{Waiting, Thinking, Working{tool}, Asking, Stopped, Failed{why}}`.
Use its names, not a third set.

### 3.2 An agent (`crates/chat/src/agents.rs`, `crates/app/src/agents.rs`)

```text
 shipped (agents/{name}/agent.md in the app)
        │ first change ✋
        ▼
 made ✋ / duplicated ✋ ─► on file ─► read ─► built for one request ─► works ─► dropped
                             ▲        │                                         │
                             │        └─ not readable: listed with the reason   │
                             └── edited ✋ (refused if it would not read) ◄──────┘
                                                                  history and memory stay
 deleted ✋ ─► file, chat and memory gone; a shipped one is there again as shipped
```

An agent is a folder, not a process. It exists while its file does and works only inside a request.
A change to the file counts from the next request. ⚠ 5

### 3.3 An instance: the Linux machine (`crates/app/src/sessions`)

```text
 Start ✋, or the agent's first command, or opening Chat (`wake`)
      ▼
 State::Asked ─► State::Running ─► State::Ended(Code | Signal | Stopped) ─► State::Closed
      │              │  ▲
      │              │  └─ terminal ✋: the person and the agent share the files
      │              └─ Stop ✋
      └─► State::Failed(why)

 reload the page ─► the machine ends; its disk stays in this browser; start again ✋
```

With long-running commands (coming) each needs its own states inside `Running`: starting, up (with
its port), ended with a code. The preview belongs to a command that is *up*, and closes with it.

### 3.4 A live piece: something the model drew in a reply (`crates/app/src/genui.rs`, `core/src/ui/reply.rs`)

```text
 written by the model ─► read and checked ──mistakes──► sent back to the model
                              │
                              ▼
                            shown ─► set by the person ✋ ─► pressed ✋ ─┬─ say:  a new request
                              ▲            (kept in memory only)       └─ call: an app tool, the press is the yes
                              │
                              └── chat reopened: drawn again from the text, what was set is lost ⚠ 7
```

Pieces from files (coming) add: file on disk ─► shown ─► file changed ─► drawn again, or *broken, with the
reason, and the last good one left up* ─► closed ✋. The same words should serve both kinds. A piece whose
request is over is still pressable; that begins a new request, and the page should show that it does.

### 3.5 Where the code's states are muddled

1. **No name for "how is this request".** It is worked out from six fields of `Page` (`app/src/chat.rs`).
2. **`Error::Stopped` means three things:** you stopped it, the answer could not be read n times, no reply
   after n steps. A failed `wake` uses it too. The page heads all of them "It stopped:" and only the words after it differ. (`react.rs`)
3. **"Stopped" differs by place.** B-side `Doing::Stopped` can go on when spoken to, yet `running.rs` lists it
   as `Ended`. For a session, `Ended(Stopped)` really is over.
4. **How a request ended is not kept.** The history has the question and no answer; after a reload nobody
   can tell a stop from a failure or a lost page.
5. **An agent has no machine of its own.** It uses "the one the Server page has open, else the newest, else a new
   one" (`app/src/desk.rs`). Opening another machine moves a working agent to it in the middle of its task. An
   agent should keep the machine it began with until the request ends.
6. **Stop does not stop everything.** Not a running tool, nor the later calls of the same answer.
7. **Words and presses are dropped** while a request runs, with no sign (`Page::send`, `say`). What a person
   set in a live piece is lost when the chat is reopened.
8. **The plan is not kept as a thing.** It is read back from history each time (`plan.rs`): Clear erases it,
   and editing a phase file changes what past steps mean.
9. **Work is listed in two places.** `running.rs` covers B-side instances and sessions; Chat has its own `Working`.
   So "0 run" can stand on the Dashboard while an agent works.
10. **One word, several things:**

| Word | Means today | Suggested |
|---|---|---|
| instance | an engine's run (Home); a Linux machine (Server); soon, one app per browser | **machine** for Linux, **chat** for a run; "instance" for neither |
| artifact | a group of tools (`engine/src/tool.rs`); a text an engine keeps (`core/src/engine/artifact.rs`); soon, a file that groups tools and skills | keep it for the last only |
| live | parts read afresh (`Live`); app-filled objects (`live.rs`); a connection (`Link::Live`); soon, pieces | **live piece** on pages; the others stay inside the code |
| server | the Linux page; this app serving a phone; the model's server | **Machines**, **this app**, **model server** |
| engine, agent | `engines/*.md` and `agents/*/agent.md` | **agent** only |

## 4. How this was checked

**Run by me.** (1) Chrome 159 without a window, new profile, an https page calling small test servers on
`127.0.0.1`: permission not given, refused and given; with and without CORS. (2) CORS questions (`OPTIONS`) sent to
each hosted API named, without a key. (3) The built page in `dist`, opened as a new visitor with the model's
port blocked. That page was served from this computer, not from https.

**Read, not run.** Safari and Firefox behaviour comes from MDN's compatibility data and the browser makers'
pages. The other apps were not run or signed in to: Hermes Agent 1.0.8 and Orca 1.4.315 from what is inside
the installed app and their documents, the rest from public documents. Cursor's documents address now leads to
`docs.grok.com/build/agents-window`; only its list of pages was read, so CU marks are the weakest.

**Not known.** No real answer was fetched from a hosted API, as that needs a key: which of them refuse
`temperature`, `max_tokens` or `chat_template_kwargs` must be tried. The page was not tried in Safari or Firefox.
"Coming" rows were taken from the plan and unfinished branches; they were not tested.

## 5. Sources

- Hermes Agent: [repository](https://github.com/NousResearch/hermes-agent), [documents](https://hermes-agent.nousresearch.com/docs/)
- Orca: [repository](https://github.com/stablyai/orca), [documents](https://orca.dev/docs)
- T3 Code: [repository](https://github.com/pingdotgg/t3code), [user documents](https://github.com/pingdotgg/t3code/tree/HEAD/docs/user)
- bolt.diy: [repository](https://github.com/stackblitz-labs/bolt.diy)
- Claude Code: [documents](https://code.claude.com/docs/en/overview.md)
- Codex: [list of documents](https://developers.openai.com/codex/llms.txt)
- OpenCode: [documents](https://opencode.ai/docs/), [repository](https://github.com/anomalyco/opencode)
- Cursor: [list of documents](https://cursor.com/docs/llms.txt)
- Pages calling this computer: [Chrome on local network access](https://developer.chrome.com/blog/local-network-access), [Firefox on the same](https://support.mozilla.org/en-US/kb/control-personal-device-local-network-permissions-firefox), [WebKit bug 171934](https://bugs.webkit.org/show_bug.cgi?id=171934)
- What each browser has: [MDN browser-compat-data](https://github.com/mdn/browser-compat-data) (`http/mixed-content.json`, `webassembly/jspi.json`, `api/GPU.json`, `api/Permissions.json`)
- CORS in local model servers: [Ollama](https://docs.ollama.com/faq) (off for other sites until `OLLAMA_ORIGINS` is set), [LM Studio](https://lmstudio.ai/docs/developer/core/server/settings) (a switch), [llama.cpp](https://github.com/ggml-org/llama.cpp/tree/master/tools/server)
- An earlier comparison in this repository: [agent/parity.md](agent/parity.md), 2026-12-16, of the B-side engine
