# Walkthrough: the engine and its hosts (part one), the app, the server, the client and the phone (part two)

This is a guided reading of the code, written to be read with the code open
beside it.

Part one (sections 1 to 8) covers four parts:

1. `crates/core/src/engine/`: the engine (it decides, it does nothing);
2. `engines/helper.md`: the prompt;
3. `crates/instance/`: the engine as one sealed `.wasm` file;
4. `crates/agent/`: `dry-agent`, the terminal program that hosts it.

Part two (sections 9 to 16) covers the rest:

5. `crates/core/src/instances.rs` and `crates/core/src/remote/`: what a
   window or a server shows of an instance, and the messages on the wire;
6. `crates/app/`: the app keeping, starting, steering and running
   instances, being a server, being a client, in a browser page and on a
   phone;
7. `crates/server/`: the HTTPS server (pairing, devices, routes, the event stream);
8. `crates/client/`: the client that pairs, pins the server's key and mirrors its instances.

Contents: 1 One page · 2 Reading order (stops 1-18) · 3 One run, paused
at every turn · 4 How to add things · 5 What can go wrong · 6 What is not
built · 7 Questions · 8 What changed on 2026-12-15 · 9 Part two: one page ·
10 Reading order, part two (stops 19-36) · 11 One message from a phone,
paused at every hop · 12 How to add things, part two · 13 What can go wrong,
part two · 14 Security, as built · 15 What is not built or not proven,
part two · 16 Questions the owner should ask of part two.

Part one was checked against the code on 2026-12-15 after the fixes listed
in section 8. On 2026-12-16 every part-one `file:line` into a file changed
since was checked again; one was wrong (`instances/running.rs`, stop 13
and question 12) and is fixed. Part two was written and checked against
the code on 2026-12-16, then updated the same day after the fixes it
asked for (the 2026-12-16 notes in stops 26, 32, 33, 34 and sections 13
to 16 say what changed; references named there point at the code after
them). A part-two `file:line` not named in those notes was not checked
again, and may have moved by a few lines in a file the fixes touched
(main.rs, connect/mod.rs, instances/mod.rs, kept.rs, shown.rs, network.rs,
the server's routes.rs, shared.rs and devices.rs).

Every command was run, and the output under it is what it printed (trimmed
where marked). The model's own words differ from run to run: when you run
a command that calls the model, expect the same shape, not the same words.

Before the commands, once:

```sh
cd ~/Downloads/Dev/dry
cargo build -p dry-agent
cargo build -p dry-instance --target wasm32-unknown-unknown --release
W=/private/tmp/claude-501/s/951876630781/scratchpad/walkthrough   # scratch, outside the repo
```

The model server is the local one at `http://127.0.0.1:8873/v1`, named in
your own endpoint file `state/models/local.md` (git-ignored, no key).

---

## 1. One page

### What was built

A model on its own only answers. The **engine** turns it into an agent: it
keeps the conversation as plain data (a **run**), says what the run waits
for next (ask the model, run a tool, ask the person, or nothing), and takes
what came back. It never does any of those things itself: it has no
network, disk or clock. A **host** does them. The first host is `dry-agent`,
a terminal program: it sends the model request over HTTP, runs the file
tools on one folder on disk, runs shell commands after asking you, and
saves the run as JSON after every step. The same engine is also compiled
into a `.wasm` file that imports nothing (the **sealed instance**); with
`--sealed`, `dry-agent` runs every engine step inside that file instead of
calling the engine directly, and nothing else changes.

### The whole thing as one drawing

The name in `[brackets]` is the trait (the Java interface) at each seam.

```text
  you type: "fix the spelling in notes.txt"
        │
        ▼
  front::talk                              crates/agent/src/front.rs:18
        │  host.say(words), then host.until_waiting(..)
        ▼
  Host  (the loop: want → do → hear → keep)  crates/agent/src/host.rs:74
        │
        │  every "what now?" and every "this came back" goes as
        │  Asked { agent, run, heard }  ──►  [Stepper] ──►  Told { run, want, problem }
        │                                     ├─ Direct: a plain call        stepper.rs:45
        │                                     └─ Sealed: inside the .wasm    sealed.rs:61
        │                                              │
        │                                              ▼
        │                         engine::step → Agent::want / Agent::hear   core engine/mod.rs:114,126
        │                                              │ words the request with
        │                                              ▼
        │                         [Wire]: Chat | Responses | Messages        core engine/wire/
        │
        │  Told.want says what to do:
        ├─ Want::Model(request) ─► [Transport] Http ─► model server ─► Heard::Replied
        ├─ Want::Tool(call)     ─► Toolbox ─► [Tool] read/write/edit ─► [Folder] DiskFolder ─► Heard::CameBack
        │                                  └► [Tool] terminal ─► sh -c in the folder ──────► Heard::CameBack
        ├─ Want::Person(call)   ─► [Approver] asks "Allow? [y/N]" ─► host.answer ─► Heard::Allowed
        └─ Want::Nothing        ─► stop: the run waits for you
        │
        │  after each step: [Keeper] InFile ─► <folder>/.dry/run.json
        ▼
  progress::lines prints each step; the model's last words are the reply   progress.rs:81
```

### The Java reader's dictionary

| Rust, as used here | Java equivalent |
|---|---|
| `trait Folder { .. }` | `interface Folder { .. }` |
| `struct Run { .. }` | a class with public fields, or a `record` |
| `struct ReadFile;` (no fields) | a stateless class; `ReadFile` is also its only value |
| `struct Always(pub bool);` | a record with one unnamed field; read it as `self.0` |
| `enum Turn { Person {..}, Model(Answer), Tool(Step) }` | `sealed interface Turn` with three `record`s implementing it |
| `enum Waits { Model, Nothing, .. }` with no data | a plain Java `enum` |
| `impl Tool for ReadFile { .. }` | `class ReadFile implements Tool { .. }` |
| `impl Run { fn new(..) .. }` | the methods of class `Run` |
| `fn want(&self, run: &Run)` | an instance method; `&self` is `this`, read-only |
| `fn hear(&self, run: &Run, ..) -> Result<Run, String>` | returns either the new run or an error message (no exception) |
| `?` after a call | "if that gave an error, return the error from this method now" |
| `Option<String>` | a nullable `String`, made explicit: `Some(text)` or `None` |
| `&x` / `&mut x` | a borrowed reference that may not / may change the thing |
| `mut self` (taking the value) | the method uses up the old object and returns a new one; the caller's old variable is gone |
| `Box<dyn Transport>` | a field typed by the interface: `Transport transport` |
| `&mut dyn Folder` as a parameter | a parameter typed by the interface |
| `impl Tool + 'static` as a parameter | "any class that implements `Tool`" (a generic `<T extends Tool>`) |
| `match x { A => .., B => .. }` | a `switch` that will not compile until every case is covered |
| `if let Some(x) = y` / `let Some(x) = y else { return .. }` | "if `y` is not null, call it `x`" / guard clause: "if null, return" |
| `matches!(x, A \| B)` | `x instanceof A \|\| x instanceof B` |
| `#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]` | generated `clone`, `toString`, `equals`, and JSON read/write (Jackson) |
| `#[serde(default)]`, `#[serde(rename_all = "snake_case")]` | Jackson annotations: missing field reads as empty; names written in snake case |
| `serde_json::Value`, `json!({..})` | Jackson's `JsonNode`, and a literal that builds one |
| `format!("{path}: no such file.")` | `String.format` with the variable named inside the braces |
| `String` / `&str` | an owned `String` / a read-only view of one |
| `&'static str` | a string literal fixed in the program |
| `'a` on a type (`Prompt<'a>`) | "this object only borrows; it must not outlive what it borrows" |
| `Vec<T>`, `BTreeMap<K, V>` | `ArrayList<T>`, `TreeMap<K, V>` |
| `.iter().map(..).filter(..).collect()` | a stream: `.stream().map(..).filter(..).collect(..)` |
| `\|card\| card.name == name` | a lambda: `card -> card.name.equals(name)` |
| `&mut dyn FnMut(&Happened)` | a `Consumer<Happened>` |
| `: Send` / `: Sync` on a trait | "safe to hand to / share with another thread" (checked by the compiler) |
| `Arc<Mutex<T>>`, `AtomicBool` | one shared object behind `synchronized`; `AtomicBoolean` |
| `impl Drop for X` | `close()` of an `AutoCloseable`, run automatically when the value goes out of scope |
| `mod card;` / `pub use card::Card;` | a package / what the package exports |
| `pub(crate)` | package-private (visible inside this crate only) |
| `static WIRES`, `const MOST_BACK` | `static final` fields |
| `#[cfg(test)] mod tests { .. }` | the test class, living at the bottom of the same file |
| `#[test]`, `#[ignore = ".."]` | `@Test`, `@Disabled("..")` |
| `unsafe { .. }`, `extern "C"`, `#[unsafe(no_mangle)]` | like JNI: code the compiler cannot check, callable from outside under a fixed name |
| a crate (`dry-core`, `dry-agent`) | a Maven module |

---

## 2. Reading order

Eighteen stops. Each is one idea. Data first, then the loop, then the
model APIs, then tools, then the files a person writes, then the seal,
then the host part by part.

### Stop 1. The run: what the program remembers

Open `crates/core/src/engine/run.rs`.

Question: what exactly is kept, so the run can be printed, saved and carried on?

Notice:
- `Run` (run.rs:13) is three fields: `engine`, `turns`, `stopped`. That is all the state of one conversation.
- `Turn` (run.rs:31) is one of three kinds: `Person { words }`, `Model(Answer)`, `Tool(Step)`. In JSON they show as `"person"`, `"model"`, `"tool"`.
- `Answer` (run.rs:85) keeps `words`, `thought`, `calls`, and `raw` (run.rs:99): the answer as its API gave it, kept only by the two APIs that need their own blocks back.
- `Step` (run.rs:127): a `call`, `allowed` (`None` = not asked), `came_back` (`None` = not done yet), `failed`. A step with `came_back: None` is what the run is waiting on (`waiting`, run.rs:207).
- `Want` (run.rs:143) is what the engine asks the host to do; `Heard` (run.rs:157) is what the host tells it back. These two enums are the whole conversation between engine and host.
- `Request` (run.rs:180) is a model request with everything but the address and the key. `KeyAs` (run.rs:193) only says *how* a key would be sent.

Two methods change a run on purpose: `stop` (run.rs:273) closes every open
step as "may have run"; `reopened` (run.rs:297) does the same, at start-up,
only for steps you had allowed (the terminal commands), so they are not run
twice.

Test to read: `a_run_saves_as_json_and_reads_back_the_same` (crates/core/src/engine/mod.rs:545).

Try it (after the trace in section 3 has made a run):

```sh
jq -c '[.turns[] | keys[0]]' $W/trace/.dry/run.json
```
```text
["person","model","tool","model","tool","model","tool","model"]
```

### Stop 2. The loop: `want` and `hear`

Open `crates/core/src/engine/mod.rs`. Read the top comment (mod.rs:1-34) first.

Question: who decides what happens next, and how?

Notice:
- `Agent` (mod.rs:61) is the engine file, the tool cards it may use, the tools this host lacks (`absent`), and the endpoint. Plain data.
- `want` (mod.rs:114) only reads. It asks `waits` (mod.rs:186), which looks at the run in this order: stopped → nothing; a step without a result → ask the person (if its card asks and no answer yet) or run the tool; a run marked to shorten, or too long for the model → ask the model for notes (`Turn::Notes`); else the last turn: a person's words or a finished tool → ask the model; a model answer with no calls, or an empty run → nothing.
- `hear` (mod.rs:126) never changes the run it is given: it clones it (`next`, mod.rs:128) and returns the new one, or an error sentence with nothing changed. Each `Heard` kind is accepted only when the run waits for it (mod.rs:132, 144, 149, 160), else `not_waited_for` (mod.rs:324).
- `answered` (mod.rs:251) is where a model reply enters the run. It pushes the `Model` turn and, in the same call, one `Tool` step per call, each with no result yet (mod.rs:254-258). So one `hear` can add several turns.
- `own_ids` (mod.rs:296) replaces a missing or repeated call id with `call-N`, because results are matched to calls by id.
- There is no step limit anywhere (mod.rs:22-24 says so). See question 3 in section 7.

Tests to read, in this order: `a_new_run_waits_for_the_person_then_asks_the_model` (mod.rs:388), `each_call_is_done_in_order_then_the_model_is_asked_again` (mod.rs:411), `a_tool_that_asks_waits_for_the_person` (mod.rs:428), `a_bad_reply_changes_nothing_and_says_why` (mod.rs:481), `words_said_while_the_model_is_asked_land_before_its_answer` (mod.rs:520).

Try it (the test names read as the loop's rules):

```sh
cargo test -p dry-core engine::tests 2>&1 | grep '^test ' | sort
```
```text
test engine::tests::a_bad_reply_changes_nothing_and_says_why ... ok
test engine::tests::a_new_run_waits_for_the_person_then_asks_the_model ... ok
test engine::tests::a_run_saves_as_json_and_reads_back_the_same ... ok
test engine::tests::a_stop_closes_every_open_call_and_waits_for_the_person ... ok
test engine::tests::a_tool_that_asks_waits_for_the_person ... ok
test engine::tests::a_tool_the_host_lacks_is_absent_and_a_call_to_it_says_so ... ok
test engine::tests::a_wrong_call_is_a_failed_step_the_model_reads ... ok
test engine::tests::an_endpoint_in_an_unknown_api_is_refused_at_the_start ... ok
test engine::tests::each_call_is_done_in_order_then_the_model_is_asked_again ... ok
test engine::tests::missing_and_repeated_call_ids_are_replaced_with_ours ... ok
test engine::tests::the_person_can_steer_between_two_steps ... ok
test engine::tests::what_was_not_waited_for_is_refused ... ok
test engine::tests::words_alone_are_the_reply_and_the_run_waits_again ... ok
```

### Stop 3. How a tool call is checked: cards

Open `crates/core/src/engine/card.rs`, then mod.rs:274-290.

Question: what happens when the model asks for a tool that does not exist, or forgets a value?

Notice:
- A `Card` (card.rs:11) is what the model is shown about a tool: `name`, `about`, `takes` (a JSON Schema object), `asks`. It is data; the code that does the tool is elsewhere (stop 6).
- `Card::of_text` (card.rs:34) builds the schema from one line per value; `asking` (card.rs:45) marks a tool that needs your yes.
- `refuses` (card.rs:53) gives a sentence when the values are not a JSON object or a required one is missing.
- In the engine, `step` (mod.rs:274) makes each new step; `refusal` (mod.rs:281) checks card, then `absent`, then "no such tool". A refused call becomes a step that already failed, with the reason as its result. The model reads it next time and can correct itself. Wrong answers are steps, not errors (mod.rs:250).

Tests: `a_call_is_refused_with_what_is_wrong` (card.rs:93), `a_wrong_call_is_a_failed_step_the_model_reads` (mod.rs:445).

Try it:

```sh
cargo test -p dry-core engine::card 2>&1 | grep '^test '
```
```text
test engine::card::tests::a_card_describes_its_values_as_a_json_schema ... ok
test engine::card::tests::a_call_is_refused_with_what_is_wrong ... ok
```

### Stop 4. One wire: chat completions

Open `crates/core/src/engine/wire/mod.rs`, then `wire/chat.rs`.

Question: how does a run become the JSON a model server reads, and how does its answer come back as an `Answer`?

Notice:
- `Wire` (wire/mod.rs:45) has five methods: `name`, `request`, `answer`, and `piece` and `whole` for an answer that comes in pieces. It does no sending (wire/mod.rs:10-11).
- `Prompt` (wire/mod.rs:36) is what a wire is given: the instructions, the cards, the turns. Built in `Agent::request` (mod.rs:221).
- `WIRES` (wire/mod.rs:67) is the one list of APIs; `named` (wire/mod.rs:70) finds one by the name in your endpoint file.
- The table at the top of chat.rs (chat.rs:3-9) maps each plain part to this API. `request` (chat.rs:26): a `system` message with your instructions, then one message per turn (`message`, chat.rs:128), `stream: true` (the answer comes in pieces, which `whole_body` puts together).
- `answer` (chat.rs:41): reads `choices[0].message`; `finish_reason == "length"` is the cut-off sentence; calls come from `tool_calls` (`call`, chat.rs:150). Chat keeps no `raw`.
- Shared helpers: `values` (wire/mod.rs:135) accepts a call's values as JSON or as JSON text; `came_back_marked` (wire/mod.rs:153) prefixes `Failed: ` for APIs with no failure flag.

Tests: `a_run_becomes_messages_in_order` (chat.rs:170), `an_answer_with_a_call_is_read` (chat.rs:194; the shape recorded from the local model).

Try it: send by hand the kind of body `Chat::request` builds, and look at the reply `Chat::answer` reads.

```sh
MODEL=$(sed -n 's/^- model: //p' state/models/local.md)
curl -s http://127.0.0.1:8873/v1/chat/completions -H 'content-type: application/json' -d "{\"model\":\"$MODEL\",\"max_tokens\":512,\"stream\":false,\"messages\":[{\"role\":\"system\",\"content\":\"You are the helper.\"},{\"role\":\"user\",\"content\":\"What is in notes.txt?\"}],\"tools\":[{\"type\":\"function\",\"function\":{\"name\":\"read\",\"description\":\"Reads a file.\",\"parameters\":{\"type\":\"object\",\"properties\":{\"path\":{\"type\":\"string\"}},\"required\":[\"path\"]}}}]}" | jq '.choices[0] | {finish_reason, message}'
```
```text
{
  "finish_reason": "tool_calls",
  "message": {
    "role": "assistant",
    "reasoning_content": "The user asks what is in notes.txt. I should read the file.",
    "tool_calls": [
      {
        "id": "call_e494064e",
        "type": "function",
        "function": {
          "name": "read",
          "arguments": "{\"path\": \"notes.txt\"}"
        }
      }
    ]
  }
}
```

`reasoning_content` becomes `Answer.thought`; `content` is absent, so
`words` is `""`; `arguments` is JSON *text*, which `values` turns into a JSON object.

### Stop 5. The other two wires: same job, different wording

Open `wire/responses.rs` and `wire/messages.rs`. Read only the table at the top of each and the two `Wire` methods.

Question: what differs between the three APIs, and how does a run move from one to another?

Notice:
- Responses (responses.rs:25): instructions sit beside the input, not in it; an answer is several input items; `store: false` (responses.rs:35), so the server keeps nothing and every step sends the whole run. Its thought items go back only when they carry `encrypted_content` (`kept_thoughts`, responses.rs:122).
- Messages (messages.rs:28): `system` beside the messages; messages must alternate user/assistant, so a person's words and tool results gather into one user message (`messages`, messages.rs:150). It sends the key in its own header and a fixed version header (messages.rs:37-38). Its own blocks go back whole, with the run's call ids put in (`kept_blocks`, messages.rs:193).
- `raw.api` says which wire wrote an answer. Each wire only sends back blocks it wrote itself (responses.rs:124, messages.rs:184); an answer from another API goes back from its plain parts (`plain_blocks`, messages.rs:219). That is how a run continues on another API.

Tests: `a_run_begun_on_another_api_continues_here` in each wire (chat.rs:291, responses.rs:259, messages.rs:368).

Try it: the same task on the other two APIs, then the responses run carried on with the messages API.

```sh
for api in responses messages; do
  mkdir -p $W/$api; printf 'The quick brown fox jumpd over the lazy dog.\n' > $W/$api/notes.txt
  ./target/debug/dry-agent --model state/models/local.md --api $api --folder $W/$api --yes --say "fix the spelling in notes.txt"
  jq -c '.turns[1].model.raw | {api, kinds: [.blocks[] | .type]}' $W/$api/.dry/run.json
done
```
```text
I'll read notes.txt to find the misspellings.
→ read {"path":"notes.txt"}
     1  The quick brown fox jumpd over the lazy dog.
→ edit {"path":"notes.txt","old":"fox jumpd over","new":"fox jumped over"}
  Edited notes.txt.
notes.txt had one misspelling: "jumpd" is now "jumped".
{"api":"responses","kinds":["reasoning","message","function_call"]}
→ read {"path":"notes.txt"}
     1  The quick brown fox jumpd over the lazy dog.
→ edit {"path":"notes.txt","old":"jumpd","new":"jumped"}
  Edited notes.txt.
Fixed the one spelling error in notes.txt: "jumpd" is now "jumped". Nothing else was changed.
{"api":"messages","kinds":["tool_use"]}
```
```sh
./target/debug/dry-agent --model state/models/local.md --api messages --folder $W/responses --yes --say "What did you change, in one sentence?"
jq -c '[.turns[] | select(.model) | .model.raw.api]' $W/responses/.dry/run.json
```
```text
I corrected "jumpd" to "jumped" in notes.txt.
["responses","responses","responses","messages"]
```

### Stop 6. Tools and the folder box

Open `crates/core/src/engine/tool.rs`.

Question: what is a tool, where does it run, and what stops it leaving its folder?

Notice:
- `Folder` (tool.rs:33): `read`, `write`, `names`. Every path is relative to the folder.
- `Tool` (tool.rs:55): `name`, `card`, `run(with, folder)`. `Ok` and `Err` are both told to the model.
- `Toolbox` (tool.rs:70) is the tools one host offers. `of_files` (tool.rs:77) gives the three file tools; `with` (tool.rs:83) adds one more. `run` (tool.rs:95) never fails: a missing tool or a tool error becomes `Heard::CameBack { failed: true }`.
- Every result is cut to `MOST_BACK` = 48 KiB (tool.rs:26, `cut_to_most` tool.rs:109), saying where it was cut.
- `path_parts` (tool.rs:130) is the one path rule every folder uses: no leading `/` or `\`, no drive at the start (`C:`, `C:\x`; `starts_with_a_drive`, tool.rs:144), no `..`. A colon inside a name (`a:b.txt`, `10:30.txt`) is an ordinary file name on a Mac or Linux, so it is allowed.
- `ReadFile` (tool.rs:173) numbers lines and lists folders; `WriteFile` (tool.rs:210) replaces a whole file; `EditFile` (tool.rs:236) replaces text found exactly once (tool.rs:261-268).
- `MemoryFolder` (tool.rs:275) is the in-memory folder: the tests use it, and the comment says a browser instance will too.

Tests: `a_path_that_leads_out_of_the_folder_is_refused` (tool.rs:387), `a_drive_is_refused_but_a_colon_inside_a_name_is_not` (tool.rs:398), `edit_says_why_it_changed_nothing` (tool.rs:375).

Try it:

```sh
cargo test -p dry-core engine::tool 2>&1 | grep '^test ' | sort
```
```text
test engine::tool::tests::a_drive_is_refused_but_a_colon_inside_a_name_is_not ... ok
test engine::tool::tests::a_long_result_is_cut_and_says_so ... ok
test engine::tool::tests::a_missing_file_and_a_missing_tool_are_results_not_crashes ... ok
test engine::tool::tests::a_path_that_leads_out_of_the_folder_is_refused ... ok
test engine::tool::tests::edit_says_why_it_changed_nothing ... ok
test engine::tool::tests::read_gives_numbered_lines_or_a_part_of_them ... ok
test engine::tool::tests::read_lists_a_folder ... ok
test engine::tool::tests::write_makes_a_file_and_edit_changes_one_place ... ok
```

### Stop 7. The files a person writes: the engine file, the prompt, the endpoint file

Open `engines/helper.md`, then `crates/core/src/engine/file.rs`, then `crates/core/src/engine/endpoint.rs`.

Question: which parts of these files does the code read, and which are passed on untouched?

**`engines/helper.md`, section by section, and what reads it:**

| lines | section | read by | what happens to it |
|---|---|---|---|
| 1 | the first words | `Engine::read` (file.rs:45) via the outline reader (`crates/core/src/ui/outline.rs:48`) | becomes `Engine.about`. Required (file.rs:68). `dry-agent` does not show it. |
| 3-7 | `## tools`: read, write, edit, terminal | file.rs:64 → `Engine.tools` → `Agent::new` (mod.rs:90-97) | each name is matched to a card the host offers, in this order; a name the host lacks goes to `absent`. Only these tools are offered to the model. |
| (none) | `## model` | file.rs:63 → `Engine.model` | allowed but not in this file. When it names one (`- local`) and `--model` is not given, `dry-agent` uses `state/models/local.md` (`model_file`, arguments.rs:107). `--model` wins when both are there. |
| 9 | `## instructions` | `split` (file.rs:82) | everything after this heading is the prompt. It must come last. The heading is matched without regard to capitals. |
| 10-14 | who the helper is, where it works | nobody in code | sent word for word as the system prompt / `instructions` / `system` by the wire (chat.rs:27, responses.rs:34, messages.rs:30). |
| 16-26 | `### How you work`: one sentence, one tool, read what came back; an answer with no call ends the turn | nobody in code | sent as is. The last rule matches the engine: an answer with no calls is the reply (`waits`, mod.rs:211). |
| 28-41 | `### Your tools` | nobody in code | sent as is. It repeats, in the owner's words, what each tool's card already says (tool.rs:173, 210, 236; terminal.rs:113). Line 40-41 ("you are told so when you call it") matches `refusal` (mod.rs:285-286). |
| 43-52 | `### Scope` | nobody in code | sent as is. |
| 54-56 | `### Done` | nobody in code | sent as is. |

Because `### ...` headings come after `## instructions`, the outline reader
never sees them; `the_prompt_is_kept_word_for_word_headings_included`
(file.rs:110) checks that the prompt is kept exactly.

**The endpoint file** (`Endpoint::read`, endpoint.rs:57): `api`, `address`,
`model`, `key`, the answer limit written with the API's own key (`max_tokens` or `max_completion_tokens` for chat, `max_tokens` for messages, `max_output_tokens` for responses), and `holds` (how many tokens the model can have in front of it; a run that grows past it is shortened). `key` holds the *name* of an environment variable;
a value that does not look like `LIKE_THIS` is refused as a pasted key
(endpoint.rs:84-88, `is_variable_name` endpoint.rs:131). An address with
`@` is refused (endpoint.rs:108). The limit defaults to 8192 tokens, sent under the
API's first key (endpoint.rs `DEFAULT_MOST`); `most` is refused, naming the
key to use. `Endpoint::read` parses the lines, then `validate` checks the
finished endpoint, API rules in `Wire::problems`. `speaking` (endpoint.rs:122) is what `--api` uses.

Tests: `every_mistake_is_said_at_once` (file.rs:123), `a_key_written_in_the_file_is_refused` (endpoint.rs:153).

Try it: a broken engine file and a broken endpoint file.

```sh
mkdir -p $W/files $W/empty
printf 'Not a real engine.\n\n## steps\n- one\n' > $W/files/bad-engine.md
printf 'A server.\n\n## endpoint\n- api: telepathy\n- address: 127.0.0.1:8873\n- model: x\n- key: sk-abc123\n' > $W/files/bad-model.md
./target/debug/dry-agent --model state/models/local.md --engine $W/files/bad-engine.md --folder $W/empty --say hi
./target/debug/dry-agent --model $W/files/bad-model.md --folder $W/empty --say hi
```
```text
bad-engine: no `## instructions` section; the prompt goes under it, last in the file
bad-engine, line 3: `## steps` is not a section an engine has (model, tools, instructions)
bad-model, line 7: `key` is the name of an environment variable (LIKE_THIS) that holds the key, never the key itself
bad-model: `telepathy` is not an API this app speaks (chat, responses, messages)
bad-model: `address` starts with http:// or https://
```

### Stop 8. The sealed step: the engine as bytes in, bytes out

Open `crates/core/src/engine/sealed.rs`. Read the drawing at sealed.rs:8-13.

Question: what is the smallest interface that still lets a host run the engine?

Notice:
- `Asked` (sealed.rs:41): `agent`, `run`, `heard` (`None` = only tell me what you want).
- `Told` (sealed.rs:53): the next `run`, its `want`, and a `problem` sentence.
- `step` (sealed.rs:75) checks the agent (it arrived as JSON, never made by `Agent::new`), then calls `hear` and `want`. A refusal is a `Told` with the old run and the reason; it is never an error.
- `step_bytes` (sealed.rs:106) is the same with JSON bytes. Bytes that are not an `Asked` still get a `Told` back (`not_asked`, sealed.rs:115). If even that cannot be written, a hand-written answer is used (`UNSAYABLE`, sealed.rs:66).
- The instance keeps nothing between two steps (sealed.rs:15-18). The whole state travels in each `Asked`.

Test: `a_conversation_through_bytes_ends_with_the_same_run_as_the_engine_directly` (sealed.rs:201).

Try it:

```sh
cargo test -p dry-core engine::sealed 2>&1 | grep '^test ' | sort
```
```text
test engine::sealed::tests::a_conversation_through_bytes_ends_with_the_same_run_as_the_engine_directly ... ok
test engine::sealed::tests::a_refused_hear_gives_the_run_back_unchanged_with_the_reason ... ok
test engine::sealed::tests::a_step_with_nothing_heard_only_says_what_the_run_waits_for ... ok
test engine::sealed::tests::an_agent_in_an_unknown_api_is_refused_with_the_reason ... ok
test engine::sealed::tests::bytes_that_are_not_json_give_a_problem_not_a_crash ... ok
test engine::sealed::tests::hearing_the_person_leads_to_the_model ... ok
test engine::sealed::tests::the_hand_written_answer_is_a_told_too ... ok
```

### Stop 9. The instance: one `.wasm` file that imports nothing

Open `crates/instance/Cargo.toml`, `crates/instance/src/lib.rs`, `crates/instance/tests/sealed.rs`.

Question: how do bytes cross into a program that can reach nothing, and how do we know it reaches nothing?

Notice:
- The drawing at lib.rs:13-23: `give(len)` makes room, the host writes the `Asked` there, `step(place, len)` returns one 64-bit number (place in the top half, length in the bottom), the host reads the `Told`, `take_back` frees it.
- `give` (lib.rs:46), `step` (lib.rs:62), `take_back` (lib.rs:76) are the only exports besides memory. `step` frees its input itself.
- `hand_out` (lib.rs:101) and `taken_back` (lib.rs:116) are the memory hand-over; they are the only `unsafe` code, each with its promise written above it.
- `pack` (lib.rs:126) only works where a place is 32 bits, which is why the tests call `answer` (lib.rs:89) instead.
- The proof of the seal is a test that reads the built file itself (tests/sealed.rs:26) and fails if section 2 (imports) is not empty: `the_built_instance_imports_nothing` (tests/sealed.rs:87). It is `#[ignore]` because it needs the built file, and it also fails if the engine source is newer than the file.

Try it:

```sh
cargo test -p dry-instance -- --include-ignored 2>&1 | grep -E '^test '
wasm-tools print target/wasm32-unknown-unknown/release/dry_instance.wasm | grep -cE '^\s*\(import'
wasm-tools print target/wasm32-unknown-unknown/release/dry_instance.wasm | grep -E '^\s*\(export'
```
```text
test tests::a_place_and_a_length_pack_into_one_number ... ok
test tests::nothing_handed_in_still_gets_an_answer ... ok
test tests::an_asked_handed_in_comes_back_as_a_told_that_waits_for_the_model ... ok
test the_reader_sees_an_import_when_there_is_one ... ok
test the_built_instance_imports_nothing ... ok
0
  (export "memory" (memory 0))
  (export "give" (func $give))
  (export "step" (func $step))
  (export "take_back" (func $take_back))
```

From here on, the host. Open `crates/agent/src/lib.rs` first: its table
(lib.rs:8-22) lists every part, its trait, the real class and the test class.

### Stop 10. The transport: one request, one reply, and where the key goes

Open `crates/agent/src/transport.rs`.

Question: what does sending do, and what keeps the key safe?

Notice:
- `Transport` (transport.rs:77): `send(endpoint, request, grows) -> Result<Reply, String>`; `grows` is handed the answer so far, only to show it, and the reply at the end is what counts. A 500 is a `Reply`, not an error; only "no reply at all" is an `Err`. The engine words what a bad status means (mod.rs:234-236).
- `Http::new` (transport.rs:105): every status is a reply, redirects are never followed, 30 s to connect (transport.rs:48), no limit once connected.
- The key: read from the variable at send time (`key`, transport.rs:219), only to https or to this machine over http (`may_carry_a_key`, transport.rs:231), added as `Bearer` or as a named header (transport.rs:186-187), and replaced by `[the key]` if the reply repeats it (`without_the_key`, transport.rs:255).
- `Recorded` (transport.rs:330) is the test transport: it answers from a list and keeps what it was sent.

Tests: `a_redirect_is_a_reply_and_the_key_goes_nowhere_else` (transport.rs:625), `a_key_goes_over_plain_http_only_to_this_machine` (transport.rs:635).

Try it: a server that is down, a key variable that is not set, a key to a far address over plain http.

```sh
printf 'Nobody home.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n- model: x\n' > $W/files/down.md
printf 'Needs a key.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: x\n- key: WALKTHROUGH_NO_SUCH_KEY\n' > $W/files/nokey.md
printf 'Far away.\n\n## endpoint\n- api: chat\n- address: http://models.example/v1\n- model: x\n- key: HOME\n' > $W/files/far.md
for m in down nokey far; do ./target/debug/dry-agent --model $W/files/$m.md --folder $W/empty --run $W/files/$m-run.json --say hi; done
```
```text
Could not reach the model server at http://127.0.0.1:1/v1: io: Connection refused (os error 61).
The model's key is read from the environment variable WALKTHROUGH_NO_SUCH_KEY, which is not set.
http://models.example/v1: a key is only sent over https://, or to this machine.
```

### Stop 11. The disk folder: the box around the file tools

Open `crates/agent/src/disk.rs`. Read the table and the "What remains" paragraph at the top (disk.rs:3-35).

Question: how does a path the model chose get checked before it touches the disk?

Notice:
- `DiskFolder` (disk.rs:54) holds two fields: `top`, the folder's real path with links followed, and `closed`, the places the host shut with `without` (disk.rs:91), so the file tools cannot read, list or change them (the app shuts its own state folder this way).
- `inside` (disk.rs:125) is the check, in order: `path_parts`; not the host's own `.dry` folder (disk.rs:127); follow every link as far as the path exists (`real_place`, disk.rs:188) and require the result under `top` (disk.rs:137-139); a link inside may not lead into `.dry` either (disk.rs:140-144); nor into a closed place (disk.rs:145-147). `write` also refuses git's own folder, because a file there can make git run a command (`in_git`, disk.rs:181, used at disk.rs:243).
- `not_a_plain_file` (disk.rs:210) refuses pipes, devices and hard links. `read` refuses files over `MOST_READ` = 16 MiB (disk.rs:50, 231).
- `holds` (disk.rs:111) is used by `main.rs` to refuse a start when a steering file sits inside the folder (`keep_steering_files_out`, main.rs:83). A file not made yet is judged by the deepest folder on its way that is there, links followed (`real_place` again), so `--run <folder>/sub/run.json` is refused on the first start too, not only on the second.
- `HOSTS_OWN` = `.dry` (disk.rs:46): the run lives there, and the engine's tools may not read or write it, so a model cannot rewrite its own history (except in the case under section 7, question 6).

Tests: `a_link_that_leads_out_of_the_folder_is_refused` (disk.rs:372), `the_hosts_own_dry_folder_is_refused` (disk.rs:411), `a_hard_link_to_a_file_outside_is_refused` (disk.rs:477), `a_file_not_made_yet_is_held_by_the_folder_it_would_be_in` (disk.rs:588), and in main.rs `a_run_file_in_a_folder_not_yet_made_inside_the_work_folder_is_refused` (main.rs:157).

Try it: a model file inside the work folder is refused at the start, and so
is a run file in a folder inside it that is not made yet.

```sh
./target/debug/dry-agent --model $W/files/down.md --folder $W/files --say hi
mkdir -p $W/gap2
./target/debug/dry-agent --model $W/files/down.md --folder $W/gap2 --run $W/gap2/sub/run.json --say hi
```
```text
/private/tmp/claude-501/s/951876630781/scratchpad/walkthrough/files/down.md: keep this file outside the folder the engine works in; the engine could change it.
/private/tmp/claude-501/s/951876630781/scratchpad/walkthrough/gap2/sub/run.json: keep the run's file in .dry/ or outside the folder the engine works in.
```

### Stop 12. The terminal tool: a real shell, asked for first

Open `crates/agent/src/terminal.rs`. Read the top comment (terminal.rs:1-46) slowly; it says what this tool does not confine, and what the short environment does and does not protect.

Question: what runs, where, with what, and how is it ended?

Notice:
- `Terminal` (terminal.rs:75): a folder and a `Stop` flag. Its card is `asking` (terminal.rs:116), so the engine waits for your yes (stop 2).
- `run` (terminal.rs:121) ignores the `Folder` it is given: the command reaches the disk directly.
- `run_in_folder` (terminal.rs:135): `sh -c <command>` in the folder, no input, output and errors in one pipe, read on a second thread that keeps only the last ~47.6 KiB (`MOST_KEPT`, terminal.rs:60; `keep_reading`, terminal.rs:257).
- The environment is cleared and only `PATH HOME USER LANG TERM TMPDIR` are passed on (`PASSED_ON`, terminal.rs:65; terminal.rs:165). That keeps the key out of `env`, nothing more: a command that looks for the key can read dry-agent's own environment with `ps -wwE -p $PPID` (terminal.rs:30-36; tried below in section 5). The real guard is you, reading each command.
- `wait_or_stop` (terminal.rs:183) looks every 20 ms: ended, or `Stop` set (then `kill`, terminal.rs:212). `kill` pauses the shell, kills every program the shell started directly (`pkill -KILL -P <shell>`), then the shell, so both halves of `sleep 30 | cat` end. A program one level further down (started by a script) is not reached. Why not a process group of its own, which would reach every level: Ctrl-C reaches only the terminal's own group, so the command would outlive dry-agent (terminal.rs:205-207). `Running`'s `Drop` (terminal.rs:224) does the same `kill` for a command left behind. No time limit.
- Exit 0 is `Ok`; anything else is `Err` with the output and `[exit N]` (terminal.rs:128).

Tests: `the_models_key_is_not_in_the_commands_environment` (terminal.rs:375), `a_background_program_does_not_hold_the_answer` (terminal.rs:385), `a_stopped_command_comes_back_stopped` (terminal.rs:394), `a_stopped_pipeline_leaves_no_program_behind` (terminal.rs:411; the sleeper writes its process id to a file, and the test asks `kill -0` whether it is gone).

Try it:

```sh
mkdir -p $W/count; printf 'one\ntwo\nthree\n' > $W/count/notes.txt
./target/debug/dry-agent --model state/models/local.md --folder $W/count --yes --say "How many lines are in notes.txt? Use the terminal (wc)."
```
```text
→ terminal {"command":"wc -l notes.txt"}
  yes: terminal
  3 notes.txt
  [exit 0]
notes.txt has 3 lines.
```

### Stop 13. The stop flag

Open `crates/agent/src/stop.rs`.

Question: how does a button on one thread end a command running on another?

Notice:
- `Stop` (stop.rs:23) is one `AtomicBool` shared by every clone (`Arc`): set with `stop` (stop.rs:34), read with `stopped` (stop.rs:41). It cannot be reset: one flag per job, never reused (stop.rs:9-11). The app makes a new one with each job it starts (`crates/app/src/instances/running.rs:156`). It sets it when a reload finds the run no longer wants that job, which is what the Stop button leads to (running.rs:147-153, stop 27), and for every busy job as the app quits (running.rs:112-116).
- The terminal tool and the transport are the two readers: the terminal ends its command (terminal.rs:185), and the transport closes the connection, so a model answer is cut off (transport.rs:116).
- In `dry-agent` the flag is made at main.rs:50 and handed to the toolbox and the transport (main.rs:51, 56); nothing else holds a clone, so in the terminal program it is never set (stop.rs:6-7). Ctrl-C ends the command and the program instead (terminal.rs:42-44). The flag is for the app's stop button.
- Stopping the run itself is a different thing: `Host::stop` (host.rs:183) closes open steps in the run (`Run::stop`, run.rs:273).

Try it:

```sh
cargo test -p dry-agent a_stopped_ 2>&1 | grep '^test ' | sort
```
```text
test host::tests::a_stopped_run_closes_its_calls_and_waits_for_the_person ... ok
test host::tests::a_stopped_run_closes_its_calls_through_the_sealed_file ... ignored, needs the built file: cargo build -p dry-instance --target wasm32-unknown-unknown --release
test terminal::tests::a_stopped_command_comes_back_stopped ... ok
test terminal::tests::a_stopped_pipeline_leaves_no_program_behind ... ok
```

### Stop 14. The approver: asking you

Open `crates/agent/src/approver.rs`.

Question: what do you see before a command runs, and what counts as yes?

Notice:
- `Approver` (approver.rs:27): `allows(call) -> Choice`; `Choice` (approver.rs:18) is `Yes`, `No`, or `NoOneThere` (input ended).
- `AskInTerminal` (approver.rs:33) prints `readable(call)` (approver.rs:72) and reads one line. Only `y` or `yes` is yes (`is_yes`, approver.rs:96).
- Control characters are written out (`plain` → `progress::printable`), so a command cannot hide part of itself on the screen (test `a_command_cannot_hide_itself_with_control_characters`, approver.rs:113).
- `Always(true)` (approver.rs:52) is `--yes` (main.rs:57).
- `NoOneThere` stops the run instead of saying no again and again (front.rs:42-45).

Try it: answer `n`, then answer with no input at all.

```sh
mkdir -p $W/refuse $W/noone; for d in refuse noone; do printf 'one\ntwo\nthree\n' > $W/$d/notes.txt; done
echo n | ./target/debug/dry-agent --model state/models/local.md --folder $W/refuse --say "How many lines are in notes.txt? Use the terminal (wc)."
./target/debug/dry-agent --model state/models/local.md --folder $W/noone --say "How many lines are in notes.txt? Use the terminal (wc)." < /dev/null
```
```text
→ terminal {"command":"wc -l notes.txt"}
terminal wants to run with:
  command: wc -l notes.txt
Allow? [y/N]   no: terminal
I tried `wc -l notes.txt` but you said no to that command, so I stopped. Would you like me to run it another way (for example via the read tool), or would you prefer something else entirely?
I'll count the lines with wc -l.
→ terminal {"command":"wc -l notes.txt"}
terminal wants to run with:
  command: wc -l notes.txt
Allow? [y/N] No one is there to answer yes or no (the input ended), so the run is stopped.
```

### Stop 15. The host loop

Open `crates/agent/src/host.rs`. Read the drawing (host.rs:3-10).

Question: what does one step do, in order, and what happens when something fails half-way?

Notice:
- `Host` (host.rs:74) holds the agent, the toolbox, and four parts behind traits: `stepper`, `transport`, `folder`, `keeper`, plus the `run` and `undelivered` (a tool's result not yet handed over; almost always `None`). It does not know which classes they are. Its debug print (host.rs:94) shows the agent, the run and `undelivered`.
- `step` (host.rs:143): first, a kept result is handed over and nothing else is done (host.rs:147-149). Otherwise ask the stepper what the run wants (`want`, host.rs:258), then do it: model (`ask_model`, host.rs:209), tool (`do_tool`, host.rs:226), or hand an `Asking(call)` out. It never waits for a person.
- `answer` (host.rs:163) takes your yes or no later. `until_waiting` (host.rs:198) repeats `step` until the run waits for you.
- Every change goes through the stepper: `want` and `hear` (host.rs:268) both build an `Asked` (host.rs:279) with a *clone* of the agent and the run. The host never calls `Agent::hear` itself. `want` asks afresh each step, though the last `hear`'s `Told` already said it; the comment at host.rs:253-257 says why (one less piece of state to keep in step, for one more crossing).
- After every step the run is kept (`keep`, host.rs:283). A failed save still moves the run on, so a tool is not run twice (`keep_then`, host.rs:291). A tool whose result the stepper could not take is not run twice either: `hand_over` (host.rs:235) keeps the result in `undelivered`, and the next `step` hands it over again.
- `Happened` (host.rs:42) is what a step did, for the screen.

Tests: `a_file_is_read_and_the_model_replies_and_the_saved_run_reads_back_the_same` (host.rs:370), `a_server_that_answers_500_ends_the_steps_and_changes_nothing` (host.rs:498), `a_save_that_fails_is_a_problem_and_the_tool_does_not_run_twice` (host.rs:526), `a_tool_whose_result_could_not_be_heard_is_not_run_again` (host.rs:539; the stepper `BreaksAtTheFirstResult` fails once, and the command `echo ran >> marks.txt` leaves one line, not two). Most host tests run twice: once with `Direct`, once through the built `.wasm` file (host.rs:364-367).

Try it:

```sh
cargo test -p dry-agent host:: -- --include-ignored 2>&1 | grep '^test ' | sort
```
```text
test host::tests::a_call_that_asks_runs_after_yes_through_the_sealed_file ... ok
test host::tests::a_call_that_asks_stops_the_steps_and_runs_after_yes ... ok
test host::tests::a_file_is_read_and_the_model_replies_and_the_saved_run_reads_back_the_same ... ok
test host::tests::a_file_is_read_and_the_model_replies_through_the_sealed_file ... ok
test host::tests::a_host_can_move_to_another_thread ... ok
test host::tests::a_new_run_waits_for_the_person ... ok
test host::tests::a_refused_call_is_told_to_the_model ... ok
test host::tests::a_refused_call_is_told_to_the_model_through_the_sealed_file ... ok
test host::tests::a_save_that_fails_is_a_problem_and_the_tool_does_not_run_twice ... ok
test host::tests::a_server_that_answers_500_changes_nothing_through_the_sealed_file ... ok
test host::tests::a_server_that_answers_500_ends_the_steps_and_changes_nothing ... ok
test host::tests::a_stepper_that_fails_is_a_problem_and_the_run_stays_as_it_was ... ok
test host::tests::a_stopped_run_closes_its_calls_and_waits_for_the_person ... ok
test host::tests::a_stopped_run_closes_its_calls_through_the_sealed_file ... ok
test host::tests::a_tool_whose_result_could_not_be_heard_is_not_run_again ... ok
test host::tests::an_allowed_call_cut_off_by_a_restart_is_not_run_again ... ok
test host::tests::an_answer_with_no_call_waiting_is_a_problem ... ok
```

### Stop 16. The saved run

Open `crates/agent/src/saved.rs`.

Question: how is the run kept, and what happens when the program starts again?

Notice:
- `Keeper` (saved.rs:21) has one method, `keep`. `InFile` (saved.rs:28) writes pretty JSON.
- `save` (saved.rs:50) writes `<file>.saving`, waits until it is on the disk (`sync_all`, saved.rs:68), then renames it over the file. A crash leaves the last whole run.
- `open` (saved.rs:73): no file = a new run; an unreadable file is an error (so it is not overwritten); a run of another engine is refused; a found run is `reopened` (run.rs:297).
- `main.rs` calls `front::carry_on` first (main.rs:60), so a run left in the middle of something finishes that before your new words.

Try it: carry on the run made in section 3, then try it with another engine.

```sh
cp -R $W/trace $W/carry
./target/debug/dry-agent --model state/models/local.md --folder $W/carry --yes --say "Which word did you change?"
jq '.turns | length' $W/carry/.dry/run.json
printf 'Another engine.\n\n## instructions\nBe brief.\n' > $W/files/writer.md
./target/debug/dry-agent --model state/models/local.md --engine $W/files/writer.md --folder $W/carry --say hi
```
```text
I changed "jumpd" to "jumped" in notes.txt.
10
/private/tmp/claude-501/s/951876630781/scratchpad/walkthrough/carry/.dry/run.json: is a run of helper, not of writer. Give another file with --run.
```

### Stop 17. The front, the progress lines, the arguments, and `main`

Open `crates/agent/src/front.rs`, `progress.rs`, `arguments.rs`, `main.rs`.

Question: how is the program put together from the parts?

Notice:
- `main` (main.rs:31) turns any `Err` into one line on the error output and exit code 1. `start` (main.rs:42) is the wiring, in order: arguments, folder, engine, which endpoint file (`model_file`), steering-file check, toolbox, agent, saved run, keeper, stepper, `Host::new` (main.rs:56), approver, `carry_on`, then `talk` (with `--say`) or `converse` (typed lines).
- `carry_on` (front.rs:26): `until_waiting`, and when a call asks, the approver, then `host.answer`.
- `progress::lines` (progress.rs:81) is what you see per step; `printable` (progress.rs:103) writes out control characters in anything from the model or a tool.
- `arguments::read` (arguments.rs:63) reads options by hand; nothing is required; `--run` defaults to `<folder>/.dry/run.json` (arguments.rs:89). `model_file` (arguments.rs:107) picks the endpoint file: `--model` if given, else `state/models/<name>.md` (from the folder you start in) when the engine's `## model` names one, else a sentence asking for one. The usage text is a function, `usage` (arguments.rs:19), and builds its list of APIs from `WIRES`.

Try it:

```sh
./target/debug/dry-agent --model state/models/local.md --fly
```
```text
`--fly` is not something dry-agent takes.

Usage: dry-agent [--model <endpoint.md>] [options]

  --model <file.md>    the model's endpoint file (default: state/models/<name>.md,
                       when the engine's `## model` names one)
  --engine <file.md>   the engine's file (default: the helper engine,
                       carried inside this program)
  --api <name>         speak another API to the same server: chat, responses, messages
  --folder <dir>       the folder the engine works in (default: here)
  --run <file.json>    where the run is kept; carried on if it is there
                       (default: <folder>/.dry/run.json)
  --sealed <file.wasm> run the engine inside this sealed instance file
                       (default: the engine built into this program)
  --yes                allow every call without asking
  --say <words>        say this, run until the reply, and stop.
                       Without it, each line typed is said in turn.
```

### Stop 18. The two steppers: direct and sealed

Open `crates/agent/src/stepper.rs`, then `crates/agent/src/sealed.rs`.

Question: what is the same and what is different when the engine runs inside the `.wasm` file?

Notice:
- `Stepper` (stepper.rs:36): `step(Asked) -> Result<Told, String>`. A refusal is a `Told` with a `problem`; `Err` means the step could not run at all. (The trait was named `Runner` until 2026-12-15; renamed because the app has its own `Runner`, which does one slow thing for an instance.)
- `Direct` (stepper.rs:45) is one line: `engine::step(asked)` (stepper.rs:49).
- `Sealed` (sealed.rs:61) holds the checked file (`module`), a per-step budget, and the current instance. `from_bytes` (sealed.rs:95) refuses a file that imports anything (sealed.rs:102-106), before it runs.
- `Instance::step` (sealed.rs:156): set fuel, `give`, write, `step`, check the answer lies inside memory (`read`, sealed.rs:176), copy it out, `take_back`.
- `BUDGET_PER_STEP` (sealed.rs:55) is fuel (about one unit per wasm instruction). It stops a broken file that loops; it is not a step limit on runs. It is also the largest run the seal can step: about 12 MB of run (sealed.rs:44-54). Past that, the person starts a new run: shortening makes what the model is sent shorter, but keeps every turn. After a broken step the instance is thrown away and a fresh one is made (sealed.rs:112-123).
- The key never crosses the seal: `Request` has no key field, and the host adds the key in the transport (stop 10). The instance sees only the *name* of the key's variable, inside `endpoint.key_from`.

Tests: `the_built_file_and_the_engine_directly_give_the_same_told_for_each_step` (sealed.rs:527), `an_instance_that_loops_is_stopped_and_a_fresh_one_answers_the_next_step` (sealed.rs:475).

Try it: the cost of the seal, and a file that is not wasm.

```sh
cargo test -p dry-agent one_step_on_a_run_of_thirty -- --include-ignored --nocapture 2>&1 | grep 'One step'
./target/debug/dry-agent --model state/models/local.md --folder $W/empty --sealed $W/files/down.md --say hi
```
```text
One step on a run of 32 turns (6251 bytes asked): directly 124.375µs, sealed 2.790459ms.
/private/tmp/claude-501/s/951876630781/scratchpad/walkthrough/files/down.md: This is not a wasm file the interpreter can run: magic header not detected: bad magic number - expected=[
    0x0,
    0x61,
    0x73,
    0x6d,
] actual=[
...(trimmed)
] (at offset 0x0).
```

> **Differs from the plan** (`docs/superpowers/plans/2026-12-15-agent-instances.md`):
> the plan's Task 1 names a `ToolCard`; the code calls it `Card`. The plan's
> trait table names tools `Read`, `Write`, `Edit`; the classes are `ReadFile`,
> `WriteFile`, `EditFile`. Task 6 puts the terminal at
> `crates/agent/src/tools/terminal.rs`; it is `crates/agent/src/terminal.rs`.
> The plan's `Approver` row lists "the app's page, a remote client"; in this
> crate only `AskInTerminal` and `Always` exist. "Where it stands" (plan line
> 259) still says "Nothing built yet." The plan's rule "one implementation
> that is only for tests" holds for `Transport`, `Keeper`, but not for
> `Stepper` (two: `Broken` and `BreaksAtTheFirstResult`), not
> for `Approver` (`Always` is also `--yes`), `Folder` (`MemoryFolder` is also
> meant for the browser) or `Tool` and `Wire` (none). The plan says adding a
> model API is "one new file ... plus one line"; it is one file plus two
> lines (`mod` and `WIRES`). The plan's `Runner` is `Stepper` here
> (`stepper.rs`).

---

## 3. One run, paused at every turn

The task: one misspelt line, the chat API, `--yes`.

```sh
mkdir -p $W/trace; printf 'The quick brown fox jumpd over the lazy dog.\n' > $W/trace/notes.txt
./target/debug/dry-agent --model state/models/local.md --folder $W/trace --yes --say "fix the spelling in notes.txt"
cat $W/trace/notes.txt
```
```text
→ read {"path":"notes.txt"}
     1  The quick brown fox jumpd over the lazy dog.
→ edit {"path":"notes.txt","old":"jumpd","new":"jumped"}
  Edited notes.txt.
→ read {"path":"notes.txt"}
     1  The quick brown fox jumped over the lazy dog.
notes.txt has one misspelling: "jumpd" is now "jumped". The rest of the file is spelled correctly.
The quick brown fox jumped over the lazy dog.
```

It took about 2 seconds, almost all of it in the model server.

Run again after the fixes in section 8 (in `$W/trace2`), the same task took
three model requests and two tools (read, edit, reply): the same path below,
minus the second read. The trace keeps the first run.

The saved run, `$W/trace/.dry/run.json` (2215 bytes; first turns shown as written, the rest one line per turn):

```json
{
  "engine": "helper",
  "turns": [
    { "person": { "words": "fix the spelling in notes.txt" } },
    {
      "model": {
        "words": "",
        "thought": "Let's first try reading the file.",
        "calls": [ { "id": "call_0850ff7d", "name": "read", "with": { "path": "notes.txt" } } ]
      }
    },
    {
      "tool": {
        "call": { "id": "call_0850ff7d", "name": "read", "with": { "path": "notes.txt" } },
        "allowed": null,
        "came_back": "   1  The quick brown fox jumpd over the lazy dog.",
        "failed": false
      }
    },
    ...
  ],
  "stopped": false
}
```
```sh
jq -c '.turns | to_entries[] | {turn: .key} + .value' $W/trace/.dry/run.json
```
```text
{"turn":0,"person":{"words":"fix the spelling in notes.txt"}}
{"turn":1,"model":{"words":"","thought":"Let's first try reading the file.","calls":[{"id":"call_0850ff7d","name":"read","with":{"path":"notes.txt"}}]}}
{"turn":2,"tool":{"call":{"id":"call_0850ff7d","name":"read","with":{"path":"notes.txt"}},"allowed":null,"came_back":"   1  The quick brown fox jumpd over the lazy dog.","failed":false}}
{"turn":3,"model":{"words":"","thought":"","calls":[{"id":"call_e1c5f810","name":"edit","with":{"path":"notes.txt","old":"jumpd","new":"jumped"}}]}}
{"turn":4,"tool":{"call":{"id":"call_e1c5f810","name":"edit","with":{"path":"notes.txt","old":"jumpd","new":"jumped"}},"allowed":null,"came_back":"Edited notes.txt.","failed":false}}
{"turn":5,"model":{"words":"","thought":"","calls":[{"id":"call_fe0315b8","name":"read","with":{"path":"notes.txt"}}]}}
{"turn":6,"tool":{"call":{"id":"call_fe0315b8","name":"read","with":{"path":"notes.txt"}},"allowed":null,"came_back":"   1  The quick brown fox jumped over the lazy dog.","failed":false}}
{"turn":7,"model":{"words":"notes.txt has one misspelling: \"jumpd\" is now \"jumped\". The rest of the file is spelled correctly.","thought":"","calls":[]}}
```

There is no `raw` field: the chat wire keeps none (chat.rs:52, `skip_serializing_if` at run.rs:98).

### Before turn 0: start-up

- `start` (main.rs:42) reads the arguments, opens `$W/trace` as a `DiskFolder`, reads the engine file, picks the endpoint file (`--model` was given, so `model_file` returns it), checks that `state/models/local.md` (and an `--engine` file, when one is given) is outside it; since 2026-12-16 the helper engine is carried inside the program (`HELPER`, arguments.rs:15; `engine`, main.rs:116), builds `toolbox` (read, write, edit, terminal), builds the `Agent` (`Agent::new`, mod.rs:89: all four of helper's tools are offered, `absent` is empty), opens the run (`saved::open`, saved.rs:73: no file yet, so `Run::new("helper")`).
- `front::carry_on` (main.rs:60) → `until_waiting` → `Host::step` (nothing `undelivered`) → `want`: the stepper is asked with `heard: None`; `waits` sees an empty run → `Want::Nothing` (mod.rs:211). The host says `Waiting`, nothing is printed.

### Turn 0: your words

- Made by: `front::talk` (front.rs:18) → `Host::say` (host.rs:134) → `Host::hear` (host.rs:268) → `Direct::step` → `engine::step` (sealed.rs:75) → `Agent::hear`, the `Said` branch (mod.rs:132-142).
- `want` before it: `Nothing`.
- The host did: nothing but keep the run (`InFile::keep` → `save`, saved.rs:50). `.dry/run.json` now exists with one turn.
- `hear` was told: `Heard::Said("fix the spelling in notes.txt")`.

### Turns 1 and 2: the model asks to read; the step waits

- Made by: one `hear`. `Host::step` → `want` → `waits` sees the last turn is `Person` (mod.rs:208) → `Want::Model(request)`, built by `Agent::request` (mod.rs:221) → `Chat::request` (chat.rs:26): system message = the whole text under `## instructions`, one user message, four tools.
- The host did: `ask_model` (host.rs:209) → `Http::send` (transport.rs:147) POSTs to `http://127.0.0.1:8873/v1/chat/completions` with no key (the endpoint names none).
- `hear` was told: `Heard::Replied { status: 200, body }`. `answered` (mod.rs:251) → `Chat::answer` (chat.rs:41) reads `reasoning_content` as `thought` and the one `tool_call`; `own_ids` keeps `call_0850ff7d` (it is new); `step` (mod.rs:274) finds the `read` card and nothing missing, so turn 2 is pushed with `came_back: null`. Then kept.
- Printed: `→ read {"path":"notes.txt"}` (`progress::lines`, progress.rs:81). The words were empty, so no words line. (The prompt asks for one sentence before each call, helper.md:18-19; on this run the model put its sentence in the thought instead.)

### Turn 2 filled: the read

- `want` before it: `waits` finds turn 2 waiting (`Run::waiting`, run.rs:207); the `read` card does not ask, so `Want::Tool(call)` (mod.rs:196).
- The host did: `do_tool` (host.rs:226) → `Toolbox::run` (tool.rs:95) → `ReadFile::run` (tool.rs:192) → `DiskFolder::names("notes.txt")` gives `None` (not a folder) → `DiskFolder::read` (disk.rs:222) checks the path (`inside`, disk.rs:125) and reads it → numbered lines. Then `hand_over` (host.rs:235) hears the result; had the stepper failed just then, the result would have been kept in `undelivered`, not lost and not read again.
- `hear` was told: `Heard::CameBack { words: "   1  The quick brown fox jumpd over the lazy dog.", failed: false }` → mod.rs:160-167 sets `came_back` on turn 2. Kept.
- Printed: the result, indented.

### Turns 3 and 4: the edit

- `want` before turn 3: the last turn is a finished `Tool` → `Want::Model` (mod.rs:208). The request now holds system, user, assistant (with `tool_calls`), and a `tool` message with the read result (chat.rs:132).
- `hear` was told `Replied { 200, .. }`; `answered` pushed turn 3 (the `edit` call) and turn 4 (its step, waiting).
- `want` before filling turn 4: `Want::Tool(edit call)`. The host ran `EditFile::run` (tool.rs:255): read the file, found `jumpd` once, wrote the file back through `DiskFolder::write` (disk.rs:241).
- `hear` was told `CameBack { words: "Edited notes.txt.", failed: false }`.

### Turns 5 and 6: the model checks its work

- Same path as turns 1-2: `Want::Model`, `Replied`, one `read` call, then `Want::Tool`, `CameBack` with the corrected line.

### Turn 7: the reply

- `want` before it: `Want::Model` (last turn is a finished tool).
- `hear` was told `Replied { 200, .. }` with `content` and no `tool_calls`. `answered` pushed one `Model` turn with no calls and no steps.
- Printed: the words (`Happened::Answered`).
- Then `until_waiting` → `step` → `want` → `waits`: last turn is a `Model` with no open steps → `Want::Nothing` → `Waiting` → `carry_on` returns `Ok`, `main` exits 0.

Count: four model requests, three tool runs, eight saves of the run file
(one after your words, one after each model answer, one after each tool).
Each host step called the stepper twice (once with `heard: None` to learn
`want`, once with the thing heard).

### The same task, sealed

```sh
mkdir -p $W/sealed; printf 'The quick brown fox jumpd over the lazy dog.\n' > $W/sealed/notes.txt
./target/debug/dry-agent --model state/models/local.md --folder $W/sealed --yes --sealed target/wasm32-unknown-unknown/release/dry_instance.wasm --say "fix the spelling in notes.txt"
jq -c '.turns[] | keys[0] as $k | {($k): (.[$k] | if $k=="model" then {words, thought, calls: [.calls[] | {name, with}]} elif $k=="tool" then {call: .call.name, came_back, failed} else . end)}' $W/sealed/.dry/run.json
```
```text
I will look at notes.txt first to find misspellings.
→ read {"path":"notes.txt"}
     1  The quick brown fox jumpd over the lazy dog.
The only misspelling is "jumpd". I will fix it.
→ edit {"path":"notes.txt","old":"jumpd","new":"jumped"}
  Edited notes.txt.
Fixed one misspelling in notes.txt: "jumpd" became "jumped". That was the only error in the file.
{"person":{"words":"fix the spelling in notes.txt"}}
{"model":{"words":"I will look at notes.txt first to find misspellings.","thought":"","calls":[{"name":"read","with":{"path":"notes.txt"}}]}}
{"tool":{"call":"read","came_back":"   1  The quick brown fox jumpd over the lazy dog.","failed":false}}
{"model":{"words":"The only misspelling is \"jumpd\". I will fix it.","thought":"","calls":[{"name":"edit","with":{"path":"notes.txt","old":"jumpd","new":"jumped"}}]}}
{"tool":{"call":"edit","came_back":"Edited notes.txt.","failed":false}}
{"model":{"words":"Fixed one misspelling in notes.txt: \"jumpd\" became \"jumped\". That was the only error in the file.","thought":"","calls":[]}}
```

Underneath, every `want` and `hear` went through `Sealed::step`
(sealed.rs:127): the `Asked` was written as JSON into the instance's memory,
the interpreter ran the engine's code compiled to wasm, and the `Told` was
copied back out, at about 3 ms a step instead of about 0.1 ms. Identical:
the host, the transport, the toolbox, the disk folder and the saved-run file
are the same native code, the engine's decisions are the same source code,
and a test (sealed.rs:527) checks that both steppers give the same `Told` for
every step. The model's answers differ (here it gave words with each call
and skipped the second read), because the model is not deterministic, not
because of the seal.

---

## 4. How to add things without touching old code

Each list was checked against the code. "Add" means new lines; nothing old changes unless said.

### A fourth model API

1. New file `crates/core/src/engine/wire/<name>.rs`: `pub struct <Name>;` and `impl Wire for <Name>` with `name` (the word used in endpoint files), `request`, `answer`, and `piece` and `whole` for an answer that comes in pieces. Copy the layout of `chat.rs` (table, impl, helpers in order, tests using `super::super::fixture`).
2. Add `mod <name>;` beside the others at `crates/core/src/engine/wire/mod.rs:19-22`.
3. Add `&<name>::<Name>` to `WIRES` at `crates/core/src/engine/wire/mod.rs:67`.
4. Endpoint files can now say `- api: <name>`; `Endpoint::read` checks it through `wire::named` (endpoint.rs:100).
5. Rebuild the instance (`cargo build -p dry-instance --target wasm32-unknown-unknown --release`): the wires are inside it.
6. The usage text lists the APIs from `WIRES` (`usage`, `crates/agent/src/arguments.rs:19`), so it shows the new one by itself. Old code that would also need a change: if the new API sends its key in a way neither `KeyAs::Bearer` nor `KeyAs::Header` covers, `KeyAs` (run.rs:193) gets a variant and `Http::send` gets an arm (transport.rs:186-187); the compiler will point at that `match`.

### A fifth tool

If it only needs files (works on any `Folder`):
1. In `crates/core/src/engine/tool.rs`: `pub struct <Name>;` and `impl Tool for <Name>` (`name`, `card` built with `Card::of_text`, `run`). Model on `EditFile` (tool.rs:236).
2. Export it on the `pub use tool::{..}` line, `crates/core/src/engine/mod.rs:52`.
3. Offer it: add `.with(<Name>)` in `toolbox` (`crates/agent/src/toolbox.rs:19`) for this host, or in `Toolbox::of_files` (tool.rs:77) for every host.
4. If you put it in its own file instead, add its `mod` line at mod.rs:36-44 as well.

If it needs the machine (like the terminal):
1. New file `crates/agent/src/<name>.rs` with `impl Tool for <Name>` (`dry_core::engine::Tool`). Use `.asking()` on its card if you must be asked first.
2. `pub mod <name>;` in `crates/agent/src/lib.rs:32-44`.
3. `.with(<Name>::new(..))` in `crates/agent/src/toolbox.rs:19`.

Either way:
- Add its name under `## tools` in each engine that may use it (`engines/helper.md:3-7`). Until then the model is not offered it (`Agent::new`, mod.rs:90-97).
- If you want the prompt to describe it, add a line under `### Your tools` (helper.md:28-38). The code does not.
- The test `the_host_offers_the_file_tools_and_the_terminal_which_asks` (toolbox.rs:28) only checks that the four are there and that the terminal asks, so a new tool leaves it as it is. Add a test of your own for the new tool.
- The instance does not need a rebuild: tools travel as cards inside each `Asked`, and the host runs them.

### A new kind of folder

1. A struct with `impl Folder for <Name>` (`read`, `write`, `names`; tool.rs:33). Check every path with `path_parts` (tool.rs:130) first, as `MemoryFolder` (tool.rs:279) and `DiskFolder` (disk.rs:221) do.
2. Hand it to the host: `Host::new(.., Box::new(<your folder>), ..)` (main.rs:56 shows the call).
3. Nothing else changes: the file tools take `&mut dyn Folder`. Note that the terminal tool ignores the folder (terminal.rs:121), so with a folder that is not on disk, commands and file tools would see different files; offer the terminal only where it shares the folder.

### A new host

`dry-agent` is one host; `Host` (host.rs:74) is meant to be reused by others.

1. Pick a `Stepper`: `Direct` (stepper.rs:45) or `Sealed::open(file)` (sealed.rs:86).
2. A `Transport` (transport.rs:77) that can reach the model from where you are (for a browser, `fetch`); keep the key rules of `Http::send`.
3. A `Folder` (above) and a `Keeper` (saved.rs:21) for where runs are kept.
4. A toolbox of what this host can really do (`Toolbox::of_files()` plus any machine tools). `Agent::new` puts the rest in `absent`, and the model is told when it calls one.
5. A front: call `say`, then `until_waiting`; when it returns `Some(call)`, show the question your way and call `answer(yes)`; offer `stop`. The `Approver` trait is only for a terminal-style front (lib.rs:24-27).
6. Run `step` on a background thread if your front must not freeze: `Host` is `Send` (test `a_host_can_move_to_another_thread`, host.rs:598).
7. A host can also skip `Host` and call `engine::step` with its own `Asked`/`Told` loop. The app does this (part two).

---

## 5. What can go wrong, and what the person sees

Two kinds. **Told to the model** (it becomes a failed step the model reads and
can correct; the run goes on). **Told to you** (the step stops with one
sentence; the run is left as it was, so trying again repeats the same step;
`dry-agent` prints it and exits 1).

### The engine (crates/core/src/engine/mod.rs, run.rs, card.rs)

| sentence | to | cause |
|---|---|---|
| `There is no tool named X. The tools are: a, b.` | model | the model called a tool the engine does not name (mod.rs:289) |
| `X is not available on this host.` | model | named by the engine, lacking on this host (mod.rs:286) |
| `X: its values must be a JSON object, a value for each name.` | model | values not an object (card.rs:55) |
| `X: it needs a, b.` | model | a required value missing or null (card.rs:68) |
| `The person said no to this call.` | model | you answered no (mod.rs:156) |
| `The person stopped the run before this answered. It may have run.` | model | `Host::stop` with a step open (run.rs:278) |
| `Stopped before it answered. It may have run.` | model | program restarted after you allowed a call that had no result (run.rs:303) |
| `The model server answered 503: busy` (status, first 400 characters) | you | any status outside 200-299 (mod.rs:236) |
| `The model server's reply is not whole JSON.` / `... is neither JSON nor a stream of events.` / `The model's answer stopped before its end: ...` | you | the body is not one JSON value, or a stream that ended before the answer did (wire/pieces.rs:103-116) |
| `The model answered with nothing: no words and no tool. Ask again.` | you | empty answer (mod.rs:242) |
| `A tool is in the middle. Say it once that is done, or stop the run.` | you | words said while a step is open (mod.rs:135) |
| `Say something first.` | you | empty words (mod.rs:138) |
| `The run did not wait for that: it waits for ..., and heard ...` | you | something told out of order (mod.rs:325) |
| `<endpoint>: \`x\` is not an API this app speaks (chat, responses, messages)` | you | unknown API at start (mod.rs:106, wire/mod.rs:77) |
| `The run has no step waiting.` | you | should not happen; `want` checks first (run.rs:231) |

### The wires (crates/core/src/engine/wire/)

| sentence | cause |
|---|---|
| `The model's answer was cut off: it passed the endpoint's answer limit. Raise \`max_tokens\` or \`max_completion_tokens\` in the endpoint's file.` (chat; messages names \`max_tokens\`, responses \`max_output_tokens\`) | `finish_reason: length` / `status: incomplete` / `stop_reason: max_tokens` (`cut_off` in wire/mod.rs) |
| `The model's reply has no \`choices\`.` (or `output`, `content`), with `: <server's message>` when it sent `error.message` | a reply of the wrong shape (wire/mod.rs:88-89) |

### The engine file and the endpoint file

| sentence | cause |
|---|---|
| `<name>: no \`## instructions\` section; ...` | heading missing (file.rs:51) |
| `<name>, line N: \`## x\` is not a section an engine has (model, tools, instructions)` | unknown section (file.rs:65) |
| `<name>: say what the engine is for, in the file's first words` | no first words (file.rs:69) |
| `<name>: \`## instructions\` is empty; ...` | empty prompt (file.rs:72) |
| `<name>, line N: <outline problem>` | a line the outline reader cannot read (file.rs:56, endpoint.rs:59) |
| `<name>, line N: \`key\` is empty: ...` | `- key:` with nothing (endpoint.rs:80) |
| `<name>, line N: \`key\` is the name of an environment variable (LIKE_THIS) ..., never the key itself` | a pasted key (endpoint.rs:85) |
| `<name>, line N: \`max_tokens\` is a number of tokens above 0` (or the API's other key) | bad answer limit |
| `<name>, line N: \`most\` is not a key any more: write the answer limit with ...` | the old `most` line |
| `<name>, line N: the answer limit is written once (it is already on line M)` | two limit lines |
| `<name>: \`max_tokens\` is the answer limit of another API; \`responses\` takes \`max_output_tokens\`` | a limit key of another API (`Wire::problems`) |
| `<name>, line N: \`x\` is not something an endpoint has (...)` | unknown line (endpoint.rs:97) |
| `<name>: \`address\` starts with http:// or https://` | no scheme (endpoint.rs:104) |
| `<name>: \`address\` holds no name or password (no \`@\`); ...` | `@` in address (endpoint.rs:109) |
| `<name>: \`model\` is the model's name, as its server knows it` | no model (endpoint.rs:115) |
| `<file>: cannot be read: ...` | the file is not there (main.rs:136) |

### The tools (all told to the model)

| sentence | cause |
|---|---|
| `This host has no tool named X.` | toolbox lacks it (tool.rs:99); normally caught earlier by the engine |
| `<path>: give a path inside the folder, such as notes.txt, not one from the top of the disk.` | leading `/` or `\`, or a drive at the start (`C:`, `C:\x`) (tool.rs:132) |
| `<path>: \`..\` leads out of the folder.` | `..` in the path (tool.rs:136) |
| `edit: \`old\` is empty. ...` / `edit: \`old\` is not in <path>. ...` / `edit: \`old\` is in <path> N times. ...` | edit cannot find one exact place (tool.rs:258-267) |
| `<path> has N lines; none from line F.` | read past the end (not a failure) (tool.rs:203) |
| `[cut here: N bytes in all, the first M shown]` | result over 48 KiB (tool.rs:120) |
| `<path>: no such file.` / `write: give the file's path.` / `<path> is a folder.` / `<a> is a file, so it cannot hold <a/b>.` | memory folder (tool.rs:282-298) |

### The disk folder (told to the model, except the first three)

| sentence | cause |
|---|---|
| `<dir>: the folder cannot be opened: ...` / `<dir>: is not a folder.` / `<dir>: the folder cannot be made: ...` | `--folder` wrong, at start (disk.rs:81-99) |
| `<path>: \`.dry\` is the host's own folder; the engine may not use it.` | the run's folder, directly or by a link (disk.rs:128, 143) |
| `<path>: cannot be checked: ...` | a link that points nowhere on the way (disk.rs:134) |
| `<path>: a link leads out of the folder.` | link to outside (disk.rs:138) |
| `<path> is not a plain file.` | pipe, device (disk.rs:213) |
| `<path>: is also a file elsewhere (a hard link); not touched.` | hard link (disk.rs:216) |
| `<path> is larger than 16777216 bytes, so it is not read. ...` | over 16 MiB (disk.rs:232) |
| `<path>: no such file.` / `<path> is not a text file.` / `<path>: cannot be read: ...` | read failed (disk.rs:235-237) |
| `<path> is a folder.` / `write: give the file's path.` / `<path>: its folder cannot be made: ...` / `<path>: cannot be written: ...` | write failed (disk.rs:247-258) |
| `(one name could not be read: ...)`, `(a name that is not text)` | inside a folder listing (disk.rs:271, 302) |

### The terminal (told to the model)

| sentence | cause |
|---|---|
| `terminal: give the command to run.` | empty command (terminal.rs:124) |
| `terminal: no pipe for the output: ...` / `... for the errors: ...` | the system refused a pipe (terminal.rs:138-139) |
| `terminal: the shell did not start: ...` | `sh` could not start (terminal.rs:143) |
| `terminal: the command could not be waited for: ...` | waiting failed (terminal.rs:192) |
| `[exit N]` (failed when N is not 0) / `[stopped by a signal]` / `[stopped by the person]` | how it ended (terminal.rs:242-247) |
| `[a program the command started is still running; what it writes later is not shown]` | a background program kept the output open (terminal.rs:158) |
| `[cut here: N bytes in all, the last M shown]` | long output (terminal.rs:301) |
| `[the output was lost]` | the reading thread crashed (terminal.rs:293) |

### The transport (told to you)

| sentence | cause |
|---|---|
| `The model's key is read from the environment variable X, which is not set.` | (transport.rs:225) |
| `<address>: a key is only sent over https://, or to this machine.` | key + plain http to another machine (transport.rs:151) |
| `Could not reach the model server at <address>: ...` | down, wrong address, no network (transport.rs:202) |
| `The model server at <address> answered N, but its reply could not be read: ...` | reply cut or not text (transport.rs:208) |
| `[the key]` in place of the key | the server repeated the key in its reply (transport.rs:247) |

### The saved run, the arguments, the start (told to you)

| sentence | cause |
|---|---|
| `<file>: is not a saved run: ...` / `<file>: the saved run cannot be read: ...` | bad run file (saved.rs:79-81) |
| `<file>: is a run of X, not of Y. Give another file with --run.` | other engine (saved.rs:83) |
| `The run cannot be put into words for its file: ...` / `<dir>: the run's folder cannot be made: ...` / `<file>: the run cannot be saved: ...` | saving failed (saved.rs:51-60) |
| `<file>: keep this file outside the folder the engine works in; ...` | engine, model or `.wasm` file inside the folder (main.rs:93) |
| `<file>: keep the run's file in .dry/ or outside the folder the engine works in.` | `--run` inside the folder, its folder made yet or not (main.rs:99) |
| `Give the model's endpoint file with --model, or name a model under \`## model\` in the engine's file.` (with the usage) | no `--model`, and the engine names none (arguments.rs:113) |
| `state/models/<name>.md: cannot be read: ...` | no `--model`, the engine names `<name>`, and no such file under the folder you started in (main.rs:136) |
| `--x needs a value after it.` / `\`--x\` is not something dry-agent takes.` (each with the usage) | arguments (arguments.rs:100, 86) |
| `No call is waiting for a yes or no.` | `answer` without a question (host.rs:169) |
| `No one is there to answer yes or no (the input ended), so the run is stopped.` | input closed while asked (front.rs:44) |
| `The typed line could not be read: ...` | reading the terminal failed (front.rs:65) |

### The sealed stepper and the instance (told to you)

| sentence | cause |
|---|---|
| `<file>: cannot be read: ...` | `--sealed` file missing (sealed.rs:87) |
| `<file>: This is not a wasm file the interpreter can run: ...` | not wasm, or invalid (sealed.rs:100) |
| `<file>: This instance file asks for N thing(s) from its host; a sealed instance asks for nothing.` | the file has imports (sealed.rs:105) |
| `This instance file shares no memory named \`memory\`.` / `This instance file has no function \`give\|step\|take_back\` of the shape an instance has: ...` | wrong exports (sealed.rs:146, 210) |
| `The instance's budget cannot be set: ...` | interpreter refused fuel (sealed.rs:142, 157) |
| `The instance used up its budget for one step without answering; it was stopped.` | loop, or a step over ~12 MB of run (sealed.rs:203) |
| `The instance broke in \`start\|give\|step\|take_back\`: ...; it was stopped.` | a trap inside (sealed.rs:205) |
| `The step is too large to hand to the instance: N bytes.` | over 4 GiB (sealed.rs:159) |
| `The instance made room for the step outside its memory.` / `The instance answered at a place outside its memory.` | a broken file (sealed.rs:164, 177) |
| `The step cannot be put into words for the instance: ...` / `The instance's answer is not a step's answer: ...` | JSON either way (sealed.rs:128, 130) |
| `The instance was handed something it cannot read as a step: ...` | inside the instance: bytes not an `Asked` (core sealed.rs:116) |
| `The instance could not write its answer as JSON.` | inside the instance, last resort (core sealed.rs:67) |

---

## 6. What is not built, said plainly

- **Built since this was written (2026-12-16)**, so no longer on this list: the model's words as it writes them, shortening a long run, and cutting off a model call. The section "Added on 2026-12-16, in the day" at the end says where each is.
- **The terminal tool is not a box.** Its own comment (terminal.rs:19-22): "The folder is only where the command starts. A command runs as the person, with all of the person's rights". It goes on (terminal.rs:25-28): a yes to a command is also a yes to every file the engine wrote before it, and `--yes` removes the only guard, the person reading the command.
- **The short environment does not hide the key.** A command is started with only six plain variables, so `env` does not show the key. But a command that looks for it can read `dry-agent`'s own environment with `ps -wwE -p $PPID` (terminal.rs:30-36), and any file you keep the key in. Checked on 2026-12-15: a run started with `WALKTHROUGH_SECRET=seen-by-the-command` in its environment, and an allowed command printed it (section 7, question 1). The real protection is you, reading each command.
- **The check-then-use gap in the disk folder** (disk.rs:24-29): a link put in place after the check and before the read or write is followed. Only something that can already make links inside the folder can use it (an allowed command, a program it left running, another program of yours). The file tools cannot make links.
- **Stopping a command reaches one level down.** `kill` (terminal.rs:212) pauses the shell, kills every program it started directly (a pipeline's parts, a program it put in the background), then the shell. A program started by a script the command ran is not reached (terminal.rs:38-42). The cost: a program you meant to leave running (`server &`) is ended by a stop too; without a stop nothing is killed.
- **No time limit on a command** (terminal.rs:38).
- **`## model` names an endpoint file only as `state/models/<name>.md` under the folder you start in** (`MODELS`, arguments.rs:9). Started from elsewhere, give `--model`.
- **No step limit, on purpose** (mod.rs:22-24). A model that keeps calling tools keeps going until you stop it (Ctrl-C here; the stop button in the app).
- **A path that starts with a drive is refused** (`C:`, `C:\x`, `d:/x`; tool.rs:144), though on a Mac or Linux `C:` is an ordinary folder name. A colon elsewhere (`a:b.txt`) is fine.
- **Output caps:** a tool result is cut to 48 KiB (tool.rs:26), a terminal keeps the last ~47.6 KiB (terminal.rs:60), `read` refuses files over 16 MiB (disk.rs:50).

---

## 7. Questions the owner should ask of this code

1. **Where exactly could the model's key leak?**
   Look at `transport.rs:147-165` and `219-266`, `terminal.rs:30-36` and `62-65`, `endpoint.rs:80-88`.
   The key is read from the variable only at send time, never written into a run, an `Asked`, the instance or a log. It is not followed through redirects and is only sent over https or to this machine. A reply that repeats it is masked. The terminal starts each command with a short environment, so `env` does not show the key. That cannot be made a real wall: an allowed command runs as you, so it can read wherever you keep the key (a shell startup file), and on this Mac it can read `dry-agent`'s own environment with `ps -wwE -p $PPID`. Checked on 2026-12-15 through `dry-agent` itself:

   ```sh
   mkdir -p $W/envcheck
   WALKTHROUGH_SECRET=seen-by-the-command ./target/debug/dry-agent --model state/models/local.md --folder $W/envcheck --yes \
     --say "Run exactly this one terminal command and tell me its output: ps -wwE -o command= -p \$PPID | tr ' ' '\n' | grep WALKTHROUGH"
   ```
   ```text
   → terminal {"command":"ps -wwE -o command= -p $PPID | tr ' ' '\\n' | grep WALKTHROUGH"}
     yes: terminal
     WALKTHROUGH
     WALKTHROUGH_SECRET=seen-by-the-command
     [exit 0]
   ...(the model's reply trimmed)
   ```
   The comment at the top of terminal.rs (terminal.rs:30-36) now says exactly this: the short environment keeps the key out of `env`, nothing more, and the real protection is the person reading each command. So the question for you: is reading each command enough, or should the key live somewhere a command cannot read (another user, a separate key-holding program)?

2. **What in a saved run could a model forge?**
   Look at `disk.rs:125-149`, `disk.rs:108-122`, `main.rs:78-102`.
   The engine's tools cannot touch `.dry/` (also through a link or in capitals), and the start refuses a run file elsewhere inside the folder. Until 2026-12-15 there was a gap: `holds` said "not inside" for a path that did not exist yet, so `--run <folder>/sub/run.json` was accepted on the first start. Now `holds` judges a missing path by the deepest folder on its way that is there, and a bare `--run run.json` by the current folder; both are refused (stop 11 shows the first). An allowed terminal command can of course change anything, `.dry/` included.

3. **What stops a run from looping forever, and why is there no step limit?**
   Look at `mod.rs:22-26`, `sealed.rs:26-29`.
   Nothing in the engine. The owner's rule is that steps are never capped; a run ends when the model gives an answer with no calls, or you stop it. The fuel budget in `Sealed` limits one step of a broken `.wasm` file, not the number of steps. With `--yes`, a model that never stops calling tools will run until Ctrl-C.

4. **What happens if the app is killed in the middle of a command?**
   Look at `run.rs:286-308`, `host.rs:163-177`, `saved.rs:50-61`.
   Your yes is saved before the command runs. On the next start, `reopened` closes that step as "Stopped before it answered. It may have run." and the model is asked what to do; the command is not run again. A file tool left open is run again, since reading or writing the same thing twice is harmless and an edit already done says its old text is gone. The save itself is all-or-nothing (temp file, sync, rename).

5. **Can a tool run twice?**
   Look at `host.rs:147-149`, `host.rs:226-248` and `host.rs:278-296`.
   Not in one run of the program. A failed *save* moves the run on anyway (`keep_then`). If the stepper fails at the `hear` after a tool ran (possible only with `--sealed`, if the instance breaks or runs out of fuel at that moment), `hand_over` keeps the result in `undelivered`, and the next `step` hands that over instead of running the tool (test `a_tool_whose_result_could_not_be_heard_is_not_run_again`, host.rs:539). What is left: `undelivered` lives in memory only. If the program ends between the failed `hear` and the next step, the result is lost, and on the next start the step is still open; a file tool is then run again (harmless), an allowed command is closed as "may have run" (question 4).

6. **Does the model see your prompt exactly as you wrote it?**
   Look at `file.rs:82-93`, `file.rs:77`, `mod.rs:222`.
   Yes, after one change: the text under `## instructions` is trimmed of leading and trailing blank space (file.rs:77). Nothing is added. The tool descriptions the model sees come from the cards in code (tool.rs:173, 210, 236; terminal.rs:113), not from the prompt; the prompt's `### Your tools` is a second, hand-kept description of the same tools.

7. **What does the sealed instance actually protect, and what does it not?**
   Look at `crates/instance/src/lib.rs:1-35`, `sealed.rs:101-106`.
   It protects against the engine code itself reaching the disk, network or clock: the file imports nothing, and the host checks that before running it. It does not make tools safer: tools run in the host, outside the seal, with the same rights as without `--sealed`. Today the engine is our own code, so the seal is a proof of shape for later (other hosts, browser, phone) more than a defence.

8. **If the model answers in the middle of my typing, where do my words go?**
   Look at `mod.rs:27-31` and the test at mod.rs:520.
   The engine cannot tell a request is out, so a host must hold your words until the reply is heard. `dry-agent` does this by being single-threaded: it does not read your next line until the run waits. A host with a background thread must do it itself (part two).

9. **Is `--yes` safe to leave on?**
   Look at `main.rs:57`, `terminal.rs:24-28`.
   No. It answers yes to every terminal command, and a command runs as you with network and all your files. It is meant for scratch folders and tests.

10. **What does a run switched between APIs lose?**
    Look at `responses.rs:96-140`, `messages.rs:150-232`, `chat.rs:128-147`.
    The plain parts (words, calls, results) always go across. The model's thought from one API is not sent to another; chat never sends thoughts back at all. Only the API that wrote a `raw` gets it back.

11. **Why does every engine step cross the seal twice?**
    Look at `host.rs:143-160`, `host.rs:253-280`.
    `Host::step` asks the stepper once with nothing heard (to learn `want`) and once with what was heard. Each crossing carries the whole agent and run as JSON. At 32 turns that is about 3 ms per crossing sealed; cheap next to a model call, but it grows with the run. The `Told` of the second crossing already holds the next `want`; the host does not keep it, on purpose (the comment at host.rs:253-257): it would be a second piece of state that every path (say, answer, stop, a failed save) must keep in step with the run, for a saving of one crossing.

12. **What does a stop leave running?**
    Look at `stop.rs:1-14`, `terminal.rs:38-46`, `terminal.rs:197-222`.
    A `Stop` is one per job and is never cleared (there is no `clear`; the app makes a new one per job, `crates/app/src/instances/running.rs:156`). Setting it ends the shell and every program the shell started directly; a program a script started is not reached, and a program you meant to leave running in the background is ended too. Is one level enough, or should a stop reach every level, at the cost of Ctrl-C no longer reaching the command (terminal.rs:205-207)?

---

## 8. What changed on 2026-12-15, after the first reading

The first version of this walkthrough listed what was confusing or wrong.
These were fixed in `crates/agent/` (and `path_parts` in the core); every
line reference above is to the code after them.

| finding | what changed | where to look |
|---|---|---|
| the short environment was said to keep the key out | the comment now says what it does (keeps the key out of `env`) and does not (a command can read it with `ps`); the person reading is the guard | terminal.rs:30-36, 62-65; section 6; question 1 |
| a run file in a folder not made yet was accepted once | `holds` judges a missing path by its deepest existing folder, and `""` as `.` | disk.rs:72-82; stop 11; question 2 |
| a tool could run twice if the stepper failed at `hear` | the result is kept in `undelivered` and handed over on the next step | host.rs:58-65, 136-142, 223-237; question 5 |
| a stop killed `sh` only | the shell's direct children are killed too; one level, so Ctrl-C still reaches them | terminal.rs:197-223; stop 12; question 12 |
| `Stop::clear` was never called | removed; one flag per job | stop.rs:1-13; stop 13 |
| `## model` was ignored | used as `state/models/<name>.md` when `--model` is not given | arguments.rs:98; stop 7, stop 17 |
| the usage text listed the APIs by hand; the toolbox test pinned the list | the usage builds from `WIRES`; the test checks the four and that the terminal asks | arguments.rs:13; toolbox.rs:28; section 4 |
| any `:` in a path was refused | only a drive at the start is | tool.rs:117-140; stop 6 |
| the sealed budget did not say what run it fits | it says about 12 MB of run, and that past it the person starts a new run | sealed.rs:44-54; stop 18 |
| `want` crosses the seal again after `hear` | left as it is, and the reason written down | host.rs:238-245; question 11 |
| `Runner` (host side) shared a name with the app's `Runner` | renamed `Stepper`, file `stepper.rs` | stepper.rs; stop 18 |

---

## 9. Part two: one page

### What was built

The engine of part one now runs inside an app. The app keeps instances
(an agent with a run and a folder of its own) in its state, runs their
slow work in the background, can be a server that other devices pair
with, and can be a client of another app's server. The same app builds
for the desktop, for a browser page and for the iPhone simulator.

Before the commands of part two, once:

```sh
cd ~/Downloads/Dev/dry
cargo build -p dry                                  # the app; its build also builds the sealed instance
cargo build -p dry-server --example serve           # a server to try by hand
B=$PWD/target/debug/dry                             # run it by this full path, never from the repo
W=/private/tmp/claude-501/s/951876630781/scratchpad/walkthrough2   # scratch, outside the repo
```

`dry --call <tool> '<json>'` opens `state/` in the **current folder**
(main.rs:411). Always `cd` into a scratch folder first; run from the repo
root, it would change your own `state/`.

### The whole app as one drawing

Every arrow that crosses a box names the trait (Java: interface) at that
seam, or the plain mechanism when there is no trait.

```text
 ┌─────────────────────────── one app process (desktop) ───────────────────────────┐
 │                                                                                  │
 │  WINDOW THREAD (GPUI)                                                            │
 │   press ─► main::make ─► tools::call_on ─► tool fn ──[Steered]──► Kept ──┐        │
 │   reload ◄──────────────────────────────────────────────────────────────┐│        │
 │     │  read_and_keep_up: serve::keep_up, connect::keep_up, state::load_from        │
 │     │                                                                   ││        │
 │     ▼                                                                   ▼▼        │
 │   running::keep_going ──[Worker]──► BACKGROUND THREAD           STORE [Store]    │
 │     (Background global,              OnThisMachine::work         state/ folder or │
 │      running.lock file)              model: HTTP  tool: disk     state/state.db   │
 │        ▲                                   │                     instances/<id>/  │
 │        └── came_back ◄── cx.spawn awaits ◄─┘                     instance.json    │
 │              heard() writes the run under ONE_WRITER ──────────► run.json         │
 │                                                                                  │
 │   every step decided by the SEALED FILE: sealed::want / hear                     │
 │     desktop: dry_agent::Sealed (interpreter)   [Stepper]                         │
 │     bytes: include_bytes!(OUT_DIR/instance.wasm), built by crates/app/build.rs   │
 │                                                                                  │
 │  SERVER THREAD (actix, own event loop)            CLIENT THREADS (two)           │
 │   routes ─[Instances]─► ForClients ──[Shelf]──►     listen: GET /v1/events        │
 │          ─[Devices]──► KeptDevices    opens the       ─► Mirror                  │
 │   events: 250 ms tick reads ForClients store per call send: outbox ─► POST        │
 │   ForClients/KeptDevices ── wake (mpsc channel) ──► window reload ◄── wake ──┘   │
 │          ▲                                                    │ [Instances]     │
 │          │ HTTPS, key pinned                                   └─ Remote, shown   │
 └──────────┼───────────────────────────────────────────────────────as [Steered]────┘
            │                                         when connect::Showing.far is set
   ┌────────┴────────┐
   │ THE PHONE (iOS) │  the same app, built for the simulator: CANNOT_SERVE,
   │                 │  CANNOT_RUN_HERE; it shows a server's instances
   └─────────────────┘  through dry_client::Remote
```

The four traits that matter in part two:

| trait | file:line | real ones | test ones |
|---|---|---|---|
| `Instances` (list, open, act, act_from, version, growing, status) | `crates/core/src/instances.rs:43-70` | `Kept`, `ForClients`, `Remote` | `fixture::Still` (instances.rs:303) |
| `Steered: Instances` (may_start, start, change_model, known_here, answered_by) | `crates/app/src/instances/steered.rs:45-78` | `Kept`, `Remote` (connect/mod.rs:97) | none of its own |
| `Owner` (may_start, code_changed): the server asks the app | `crates/server/src/shared.rs:33` | `ForClients` (clients.rs:46) | `Fixed` (shared.rs:44) |
| `Worker` (work one job) | `crates/app/src/instances/worker.rs:35` | `OnThisMachine` | `Scripted` (worker.rs:74) |
| `Devices` (list, find, add, forget, seen) | `crates/server/src/devices.rs:34` | `KeptDevices` (app) | `MemoryDevices` (devices.rs:92) |
| `Shelf` (open a store from any thread) | `crates/app/src/store/shelf.rs:30` | `StateFolder` | `InMemory` |

### Files, and the one question each answers

Checked name by name. Where the map you were given differs from the
code, the line says so.

```text
host.rs                  what this machine can do: CANNOT_SERVE, CANNOT_CONNECT, CANNOT_RUN_HERE,
                         DEVICE_NAME, the tools offered, no_model, and the per-target network tools
instances/mod.rs         Whole; start, steer, heard, reopen_all, jobs → ToDo; ONE_WRITER
                         ("again" is a private step of steer, Steer::Again)
instances/documents.rs   instance.json + run.json + instance-versions.txt; read, all, write
instances/models.rs      save_model, endpoint, endpoint_file
instances/sealed.rs      want / hear over the carried instance.wasm (CARRIED)
instances/worker.rs      Worker trait; OnThisMachine (and Scripted for tests)
instances/running.rs     Background global: running.lock, begin, keep_going, came_back,
                         acted_on, not_kept
instances/steered.rs     the Steered trait (may_start, start, answered_by)
instances/kept.rs        Kept: Steered over a borrowed store; act_from keeps who answered
instances/shown.rs       card / panel / turns / question words; On::{ThisMachine, Server}
web/worker.rs            InPage (the browser's worker; no trait: its work is async)
web/running.rs           Background (the browser's), begin, keep_going, came_back
web/sealed_in_page.rs    the browser runs the carried file itself
web/fetch.rs             the browser's transport to the model server
serve/mod.rs             Serving global, Held, Move, moves, keep_up, card
serve/clients.rs         ForClients (the switches, the wake)
serve/devices.rs         KeptDevices (devices.json, seen.json)
serve/identity.rs        the server's key and certificate, kept
connect/mod.rs           Showing { far, failed }; switch → Stay / Connect / Leave / Move;
                         connect_by_link, look_at_server, pair_with_server, disconnect
wake.rs                  reload_when_woken
network.rs               the wish (may_start, may_answer, pairing), yes_or_no, and every card's words
live.rs                  the objects the pages read that the app fills while it runs, and their saves
```

### The paths

```text
press:   main::make (main.rs:481)
           ├─ connect::press::over_the_network(&call) (press.rs:31) names it → over_the_network (main.rs:504): card says "Connecting…", work on a background thread
           └─ call_and_show (main.rs:591) → with_steered (main.rs:689) → tools::call_on (tools.rs:62)
                → the tool → instances::running::acted_on (running.rs:218) → reload (main.rs:618)
reload:  read_and_keep_up (main.rs:670) → serve::keep_up (serve/mod.rs:145), connect::keep_up (connect/mod.rs:155)
           → state::load_from(store, fonts, steered, network, held) (state.rs:220)
         then running::keep_going(cx, &loaded.instances) (main.rs:660): the instances KEPT HERE, always
steps:   keep_going (running.rs:144) → jobs (mod.rs:450) → Worker::work on a background thread (running.rs:163)
           → came_back (running.rs:188) → heard (mod.rs:377) → reload → keep_going …
phone:   route (routes.rs:247 act) → ForClients::act_from (clients.rs:106: switches, then Kept)
           → Kept::act_from (kept.rs:116) → steer (mod.rs:266) → wake (clients.rs:116)
           → reload_when_woken (wake.rs:26) → reload
```

### More of the Java reader's dictionary

Only what part two's code uses.

| Rust, as used here | Java equivalent |
|---|---|
| `cx: &mut App` | the one application object, handed to every function that may read or change app-wide state; GPUI code only runs with it in hand, on the window's thread |
| `impl Global for Showing {}`; `cx.set_global`, `cx.try_global`, `cx.global_mut` | an application-scoped singleton registered by type: `app.put(Showing.class, value)`, `app.find(Showing.class)` |
| `cx.spawn(async move \|cx\| { … })` | a task on the window's own thread (like posting to the Swing event thread) that may pause at each `.await` without blocking the window |
| `cx.background_executor().spawn(async move { … })` | `executor.submit(() -> …)`: the work runs on another thread; awaiting it from a `cx.spawn` task is `future.get()` without blocking the window |
| `.detach()` | let the task run on with nobody holding its `Future` |
| `std::sync::mpsc::channel()`, `Sender`, `Receiver` | a `BlockingQueue` with one taker: `send` is `offer`, `recv` is `take` (it ends with an error once every sender is gone) |
| `Arc<Mutex<Mirror>>` | a shared object guarded by `synchronized`; `Arc` is the shared reference, counted, usable across threads |
| `Rc<InPage>` | the same shared reference, for one thread only (the browser page has one) |
| `static ONE_WRITER: Mutex<()>` | `static final Object LOCK = new Object();` used only as `synchronized (LOCK) { … }` |
| `File::try_lock()` on `state/running.lock` | `FileChannel.tryLock()`: an operating-system lock, held while the file is open |
| `AtomicBool` | `AtomicBoolean` |
| `async fn post_say(…)` and `.await` (actix handlers, the browser's `fetch`) | a method returning a `CompletableFuture`; `.await` is "continue here when it completes", without holding the thread |
| `#[cfg(target_os = "ios")]`, `#[cfg(target_family = "wasm")]` | a compile-time `if`: the code under it exists only in that build (no Java equivalent; think of a separate source set per platform) |
| `include_bytes!(concat!(env!("OUT_DIR"), "/instance.wasm"))` | a resource file baked into the jar at build time, read as a `byte[]` constant |
| `wasm_bindgen`, `JsValue`, `JsFuture` | the bridge to the browser's JavaScript objects: `JsValue` is "any JS value", `JsFuture` turns a JS `Promise` into something `.await` can wait on |
| `impl ServerCertVerifier for Pinned` (rustls) | a `X509TrustManager` you wrote yourself: it decides whether to trust the server's certificate, here by comparing one hash |
| `tool! { fn name(store, instances, args…) -> Result<String, String> { … } }` | an annotation processor in one: from one function it writes the argument class (read from JSON, described as a JSON schema) and registers the tool in a global list at start-up (`inventory`, like `ServiceLoader`) |
| `unfold(state, next_chunk)` | a generator: call `next_chunk(state)` again and again, each time with the state it handed back, until it says "no more" |

---

## 10. Reading order, part two

Each stop as in part one: what to open, the question, what to notice, the
test that proves it, and one command to try.

### Stop 19. The seam: what a window or a server shows of an instance

Open `crates/core/src/instances.rs`.

Question: how can one page draw an instance kept on this machine and one
mirrored from another machine, without knowing which?

Notice:
- `Instances` (instances.rs:43-70) is the seam: `list`, `open`, `act`, `act_from`, `version`, `growing`, `status`. Every method answers at once; none waits on the network.
- `act_from` (instances.rs:55-58) is `act` with the device's name; its default forgets the name. Only `Kept` keeps it (kept.rs:116), so the Mac can say who answered.
- `Summary` (instances.rs:85) is a card, `Shown` (instances.rs:144) is a card plus the whole run. Neither carries the agent, the endpoint or a path on disk: a client can never learn the model's address or key.
- `Doing` (instances.rs:127) is computed from what the run waits for (`doing`, instances.rs:208), never stored.
- `Action` (instances.rs:160-176): `Say`, `Stop`, `Allow { id, call, yes }`, `Start`, `Again`, `Shorten`. `Allow` names the call it answers, so a yes is refused when another call waits.
- `Link` (instances.rs:189): `Here`, `Connecting`, `Live`, `Lost`, `Removed`. It is the only thing a page reads to know where the instances are.

Test: `fixture::Still` (instances.rs:303) is the test class every server and client test uses; `asking()` (instances.rs:407) is one instance waiting on a yes for `shell: ls`.

Try it:

```sh
cargo test -p dry-core instances:: 2>&1 | grep -E 'test result'
```
```text
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 204 filtered out; finished in 0.00s
```

### Stop 20. The wire: messages, the invite link, the stream, the mirror

Open `crates/core/src/remote/mod.rs`, `invite.rs`, `stream.rs`, `mirror.rs`.

Question: what crosses the network, and how does a client rebuild the server's state from it?

Notice:
- `PROTOCOL = 1` (mod.rs:49). Every message is a plain struct: `Hello` (mod.rs:53), `PairAsk` (mod.rs:65), `Paired` (mod.rs:72, its `Debug` hides the token), `Words`, `Answer`, `Start`, `Done`, `Listed`, `Problem` (mod.rs:129).
- `Code` (mod.rs:163) is the refusal's kind, and `Code::status` (mod.rs:202) its HTTP status. An unknown code reads as `Unknown`, so a newer server does not break an older client.
- `instance_id` (mod.rs:147) is checked on both sides: 1 to 40 of `a-z`, `0-9`, `-`. An id can never become a path.
- The invite link (invite.rs:94, 99): `https://<address>:<port>/#pair=<code>&pin=<43 base64url>`. The part after `#` never reaches a server. `Pin::short` (invite.rs:70) is the check words: the first 80 bits of the pin as 16 letters in four groups.
- The event stream is Server-Sent Events: `frame` (stream.rs:51) writes `event: <name>` / `data: <json>` / blank line. `Reader::feed` (stream.rs:87) reads bytes in any chunking back into events, and drops a line past 8 MiB (`MOST_LINE`, stream.rs:44) instead of growing.
- `Mirror` (mirror.rs:39) is the client's copy: `hello` replaces everything (mirror.rs:114), `instance` replaces one (mirror.rs:135), `gone` removes one, `bye` with `not_paired` sets `Removed` and clears what was shown (mirror.rs:101-110). Only the 20 newest notes are kept (`MOST_NOTES`, mirror.rs:35).

The route table at the top of `remote/mod.rs` (mod.rs:8-20) lists the same routes the server has (routes.rs:15, 81).

Test: `a_frame_split_into_small_chunks_reads_the_same` (stream.rs:217), `removed_clears_what_was_shown` (mirror.rs:289), `an_invite_link_reads_back_as_the_same_invite` (invite.rs:277).

Try it:

```sh
cargo test -p dry-core remote:: 2>&1 | grep -E 'test result'
```
```text
test result: ok. 33 passed; 0 failed; 0 ignored; 0 measured; 182 filtered out; finished in 0.06s
```

### Stop 21. How an instance is kept: two documents and a counter

Open `crates/app/src/instances/mod.rs` (lines 81-130), `documents.rs`, `models.rs`.

Question: what is on disk for one instance, and what does each field mean?

Notice:
- `Instance` (mod.rs:89) is `instance.json`: `number`, `engine`, `model` (the endpoint file's name), `agent` (the engine, the tool cards and the endpoint, made once at start; `null` when it could not be made), `failed` (a sentence, or `null`), `answered_by` (call id → who said yes or no), `version`. The `id` is not stored: it is the folder's name.
- `run.json` is part one's `Run`, unchanged.
- `write` (documents.rs:96) is three writes: the counter `instance-versions.txt`, then `run.json`, then `instance.json`. The version is one more than the highest any instance ever had (documents.rs:97), so it only grows; `Kept::version` is that counter (`highest_version`, documents.rs:109). The comment above `write` (documents.rs:83-95) says what holds this together: the one-writer lock (stop 29).
- A missing model file does not refuse the start: the instance is kept with `agent: null` and `failed` saying what to do (mod.rs:254-257; `models::endpoint`, models.rs:37). `Try again` then makes the agent (`again`, mod.rs:334).
- `save_model` (models.rs:64) refuses a file that does not read as an endpoint; a key is never written, only the name of the environment variable that holds it.

Test: `a_missing_model_file_keeps_the_instance_failed_with_the_reason` (mod.rs:561), `the_kept_documents_read_back_the_same` (mod.rs:828).

Try it (no window; the steps of stop 23 to 27 continue in this folder):

```sh
mkdir -p $W/start && cd $W/start
$B --call start_instance '{}'
cat state/instances/helper-1/instance.json state/instances/helper-1/run.json state/instance-versions.txt
```
```text
helper-1: kept, but it cannot start: No model to ask: fill in A model to ask on the home page, named local, or make the file models/local.md in the state folder, such as
## endpoint
- api: chat
- address: http://127.0.0.1:1234/v1
- model: the-models-name
then press Try again.
{
  "number": 1,
  "engine": "helper",
  "model": "local",
  "agent": null,
  "failed": "No model to ask: fill in A model to ask on the home page, named local, or make the file models/local.md in the state folder, such as\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1234/v1\n- model: the-models-name\nthen press Try again.",
  "answered_by": {},
  "version": 1
}
{
  "engine": "helper",
  "turns": [],
  "stopped": false
}
1
```

The exit code was 0: a start that cannot reach a model is still a start.
Now the model file, and Try again:

```sh
T=$(printf 'The model on this machine.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: Qwen4-35B-A3B-Deckard-CP2-q4q8-mtp\n')
$B --call save_model "$(jq -n --arg t "$T" '{name:"local",text:$t}')"
$B --call retry_instance '{"id":"helper-1"}'
```
```text
models/local.md: kept; an instance that failed for want of it goes on with Try again
helper-1: trying again
```

`instance.json` now has `"failed": null`, `"version": 2`, and an `agent`
of 4570 bytes with four keys: `engine`, `cards` (`read`, `write`, `edit`,
`terminal`), `absent` (empty: this host has every tool the engine names)
and `endpoint`. The agent is copied into the instance, so a later change
to `models/local.md` does not reach an instance already made (stop 36,
question 21).

### Stop 22. The tool macro: one function, one tool

Open `crates/app/src/tools.rs` lines 40-100 and 244-305, then 816-1066.

Question: how does one Rust function become a button's call, a `--call` from the terminal, and a tool an agent can call?

Notice:
- `macro_rules! tool` (tools.rs:259) has two shapes: a tool that takes `store` only, and one that takes `store` then `instances: &dyn Steered`. Anything else does not compile (doc at tools.rs:244-256).
- For each tool it writes a struct of the arguments with `#[serde(deny_unknown_fields)]` (tools.rs:281-286), a `run` that reads it from JSON (tools.rs:288-299), and an `inventory::submit!` (tools.rs:301-303) that adds it to the list before `main` runs.
- `call` (tools.rs:57) always steers the instances kept in the store (`Kept::new(store)`). `call_on` (tools.rs:62) steers what it is given: the window passes the far server's mirror while connected (`main::with_steered`, main.rs:689).
- The instance tools are each one line over the seam: `start_instance` (tools.rs:821), `say_to_instance` (848), `answer_instance` (863), `stop_instance` (883), `retry_instance` (896), `shorten_instance` (910). The network tools: `serve` (962), `pair_device` (975), `forget_device` (986), `allow_starting` (998), `allow_answering` (1011), `connect_by_link` (1024), `look_at_server` (1036), `pair_with_server` (1048), `disconnect` (1059).

Test: `the_instance_tools_start_say_answer_and_stop_through_the_store` (tools.rs:1403).

Try it:

```sh
$B --tools | jq -r '.tools[].name' | grep -E 'instance|serve|pair|connect|device|allow|server'
```
```text
allow_answering
allow_starting
answer_instance
connect_by_link
disconnect
forget_device
look_at_server
pair_device
pair_with_server
retry_instance
say_to_instance
serve
shorten_instance
start_instance
stop_instance
```

### Stop 23. Path one: pressing +

Open `ui/components/start-button.md`, `crates/app/src/main.rs:470-603`, `instances/kept.rs:135-171`, `instances/mod.rs:231-262`.

Question: what runs, on which thread, between the press and the new card?

Notice, in order (all on the window's thread):
1. The button's call is `start-instance`. `press` (main.rs:470) → `make` (main.rs:481) → `call_and_show` (main.rs:591).
2. `call_and_show` opens the store, then `with_steered` (main.rs:689): while connected, the far server's `Remote`; else `Kept::new(store)`.
3. `tools::call_on` (tools.rs:62) → `start_instance` (tools.rs:821): refused at once when `may_start()` is false (tools.rs:836-838). For `Kept`, that is "not on a phone" (kept.rs:137-139); for `Remote`, the server's switch (connect/mod.rs:98-100).
4. `Kept::start` (kept.rs:141) → `instances::start` (mod.rs:231) → `start_in` (mod.rs:237): refused on a phone (`CANNOT_RUN_HERE`, mod.rs:238-240); the engine is read from the file the app carries (`carried`, mod.rs:241; `ENGINES`, mod.rs:76); the model name checked (mod.rs:246); a folder of the person's, when one was given, made ready (mod.rs:248-251); then **under the writer's turn** (`one_writer()`, mod.rs:252) the next number, the agent made or the reason kept, and `write`.
5. Back in `call_and_show`: `running::acted_on` (running.rs:218) clears the "not kept" holds; `reload` (main.rs:618) reads everything again and starts jobs (`keep_going`, main.rs:660). A new instance waits for words, so no job starts yet.

Try it: stop 21 did exactly this, from the terminal.

### Stop 24. Path two: sending a message

Open `ui/components/instance-panel.md`, `crates/app/src/live.rs:170-198`, `instances/kept.rs:54-69`, `instances/mod.rs:266-327`.

Question: where do the words go, and what makes the model be asked?

Notice:
1. The panel's form is a `save_data` call on the live object `instance` (`fill.rs:241-253` in core makes every form a `save_data`). `save_data` (tools.rs:766) sees a live place (tools.rs:781-782) and hands it to `live::save` (live.rs:174), which turns the box's `message` into `say_to_instance` (live.rs:188-191).
2. `say_to_instance` (tools.rs:848) → `Kept::act` → `act_as(…, &Who::Here)` (kept.rs:54) → `steered` (kept.rs:66): the instance must exist (`not_found`), then `steer` (mod.rs:266).
3. `steer` takes the writer's turn (`one_writer()`, mod.rs:267, on the lock `ONE_WRITER`, mod.rs:85), reads the instance **inside** it (mod.rs:268), and calls `told` (mod.rs:278; defined at mod.rs:302) with `Heard::Said(words)`.
4. `told` asks the sealed file what the run becomes (`sealed::hear`, mod.rs:311), keeps the new run, clears `failed`, and writes (mod.rs:323-325).
5. The reload after the press finds the run waiting for the model, and `keep_going` starts a job (stop 25).

Test: `saying_something_makes_the_run_ask_the_model` (mod.rs:719).

Try it (same folder as stop 21):

```sh
$B --call say_to_instance '{"id":"helper-1","words":"How many lines does notes.txt have?"}'
cat state/instances/helper-1/run.json; grep version state/instances/helper-1/instance.json
$B --call say_to_instance '{"id":"helper-9","words":"hi"}'; echo "exit $?"
```
```text
helper-1: said
{
  "engine": "helper",
  "turns": [
    {
      "person": {
        "words": "How many lines does notes.txt have?"
      }
    }
  ],
  "stopped": false
}
  "version": 3
helper-9: no instance by that id
exit 1
```

No window is open, so nothing asks the model: `--call` only writes. The
window is what runs steps.

### Stop 25. Path three: a step finishing in the background

Open `crates/app/src/instances/running.rs` (whole), `worker.rs:35-69`, `mod.rs:377-440`.

Question: who asks the model, on which thread, and how does the answer get back into the run without two writers colliding?

Notice:
- `begin` (running.rs:88) runs once at start: take `state/running.lock` (`only_runner`, running.rs:130), close calls a restart cut off (`reopen_all`, mod.rs:425), set the `Background` global (running.rs:104), and on quit stop every busy job, a command or a model call, and wait a moment for them to see it (running.rs:112-123).
- `keep_going` (running.rs:144), after **every** reload: `jobs` (mod.rs:450) decides what to start and stop from the instances read and the busy list. It only decides.
- For each job: a new `Stop` (running.rs:156), the work on a background thread (`background_executor().spawn`, running.rs:163), and a window-thread task that waits for it (`cx.spawn`, running.rs:167-171).
- `OnThisMachine::work` (worker.rs:46): a model call goes over HTTP (`Http::new(stop).send`, worker.rs:52-53); a tool runs in the instance's folder (`state/folders/<id>`, or the person's own folder it was started in) (worker.rs:56-64). It does one slow thing and decides nothing.
- `came_back` (running.rs:188) on the window's thread: `heard` (mod.rs:377) under `ONE_WRITER` checks that the run **still wants exactly what was asked** (mod.rs:391-397); if the person spoke meanwhile, the reply is dropped and the model is asked again with their words. Then the job is no longer busy, and `reload` starts the next step. There is no timer.
- A result that could not be kept is said (running.rs:199-203) and its instance gets no new job until the person presses something (`passed_by`, running.rs:178; `acted_on`, running.rs:218).

Test: `a_whole_run_reads_a_file_and_the_reply_is_kept` (worker.rs:256), with a scripted model. The live one below uses the real model and the same functions the window uses (`jobs`, `OnThisMachine::work`, `heard`), without a window.

Try it:

```sh
mkdir -p $W/live/models && cp ~/Downloads/Dev/dry/state/models/local.md $W/live/models/
DRY_LIVE_STATE=$W/live cargo test -p dry live -- --ignored --nocapture 2>&1 | grep -v Compiling
```
```text
running 1 test
asked: terminal
{
  "command": "wc -l notes.txt"
} -> yes
asked: terminal
{
  "command": "cat notes.txt | wc -l; wc -c notes.txt"
} -> yes
asked: terminal
{
  "command": "printf '\\n' >> notes.txt; cat notes.txt; wc -l notes.txt"
} -> yes
--- You
Read notes.txt, fix the spelling mistakes, then use the terminal to count its lines and tell me the count.
--- The model
I'll read notes.txt first to see its contents.
--- read: notes.txt
   1  Rember to by milk.
   2  The meating is on Tusday.
--- The model
Now I'll fix the spelling mistakes.
--- write: notes.txt, Remember to buy milk.
Wrote notes.txt: 2 lines.
--- terminal: wc -l notes.txt
1 notes.txt
[exit 0]
[… two more terminal calls and the reply, trimmed …]
=== notes.txt
Remember to buy milk.
The meeting is on Tuesday.

=== doing: Waiting, version 16
test instances::worker::tests::live_a_spelling_fix_and_a_line_count_on_the_model_server ... ok
```

Version 16: one write per step heard, each starting from the highest version.

### Stop 26. Path four: yes or no

Open `ui/components/question-card.md`, `instances/shown.rs:247-262`, `instances/kept.rs:70-82`, `instances/mod.rs:286-298`.

Question: how is a yes kept from reaching a call the person did not see, and where is it written who said it?

Notice:
- The question card carries the call's id (`call`, shown.rs:261) and the yes button sends it with the answer (question-card.md: `call: {call}`).
- `answer_instance` (tools.rs:863) reads "yes"/"no" (`network::yes_or_no`, network.rs:142) and acts `Action::Allow { id, call, yes }`.
- `Kept::allowed` (kept.rs:75) hands the call id to `steer(Allow { call, yes, by })`; `allowed` (mod.rs:286) checks, **under `ONE_WRITER`**, that the run waits on that exact call, and refuses with "…no longer the one waiting…" (mod.rs:293) otherwise; `Kept` turns that sentence into the code `stale` (kept.rs:78-81). Then it writes `answered_by[call id] = by` (mod.rs:295) and tells the run. Since 2026-12-16 the check and the write are under one lock; before, the check ran outside it.
- `by` is a `Who` (core instances.rs:75): `Here`, or `Device { id, name }`. `turns` (shown.rs:201) adds "; allowed from <name> (<id>)" or "; told no from <name> (<id>)" to the tool's line for a device, nothing for here (shown.rs:215-217). A device that calls itself "here" still shows as a device.

Test: `who_answered_a_question_is_kept_beside_the_call` (kept.rs), `a_device_named_here_is_kept_as_a_device` (kept.rs:345), `a_yes_for_an_old_question_never_lands_on_a_newer_one` (mod.rs:869, two threads, 20 rounds), `a_terminal_call_the_person_refuses_never_runs` (worker.rs:275).

Try it (no call is waiting in `$W/start`, so any answer is stale; then a word that is not yes or no):

```sh
$B --call answer_instance '{"id":"helper-1","answer":"yes","call":"call-1"}'; echo "exit $?"
$B --call answer_instance '{"id":"helper-1","answer":"maybe","call":"call-1"}'; echo "exit $?"
```
```text
helper-1: that question is no longer the one waiting, so the answer was not given.
exit 1
"maybe": the answer is yes or no
exit 1
```

### Stop 27. Path five: stop

Open `instances/mod.rs:266-327` (the `Stop` arm), `instances/running.rs:144-157`, and part one's stop 13.

Question: how does a press on the window's thread end a command running on a background thread?

Notice:
1. `stop_instance` (tools.rs:883) → `steer(Stop)` → `told(Heard::Stopped)`: the run closes every open call and is marked `stopped` (written under `ONE_WRITER`).
2. The reload after the press: `jobs` (mod.rs:450) sees the busy job's instance now wants something else (mod.rs:463-470) and puts it in `stop`.
3. `keep_going` sets that job's flag (running.rs:151-153). The terminal tool, polling it, kills the shell and its direct children (part one, stop 12). A model call is cut off too: the transport looks at the same flag, closes the connection, and the job comes back with nothing to say (`cut_off`, running.rs). If the whole reply came in that very moment, `heard` drops it, because the run no longer wants it.

Test: `a_busy_job_whose_run_was_stopped_is_stopped` (mod.rs:783), `a_stopped_command_comes_back_stopped` (worker.rs:235).

Try it:

```sh
$B --call stop_instance '{"id":"helper-1"}'
cat state/instances/helper-1/run.json; grep version state/instances/helper-1/instance.json
```
```text
helper-1: stopped
{
  "engine": "helper",
  "turns": [
    {
      "person": {
        "words": "How many lines does notes.txt have?"
      }
    }
  ],
  "stopped": true
}
  "version": 4
```

### Stop 28. The sealed file inside the app

Open `crates/app/build.rs:48-100`, `crates/app/src/instances/sealed.rs`.

Question: the app decides every step through the same `.wasm` file part one built. How does the file get into the app, and how do we know it decides as the engine does?

Notice:
- `carry_the_instance` (build.rs:69) runs a second `cargo build -p dry-instance --target wasm32-unknown-unknown --release --offline --locked` (build.rs:84) into its own folder under `OUT_DIR` (build.rs:56, 79), because the outer cargo holds `target/` locked until the script ends. It removes the outer build's flags first (build.rs:91-93) and copies the result to `OUT_DIR/instance.wasm` (build.rs:98-100).
- It reruns only when `crates/instance` or the core's source changed (build.rs:72-74). Without the wasm target installed it stops with the sentence to run `rustup target add` (build.rs:75-77).
- `CARRIED` (sealed.rs:32) is `include_bytes!` of that file: the bytes are inside the program, on every target.
- `step` (sealed.rs:61-67): a **fresh** `dry_agent::Sealed` per step, with the per-step budget. Nothing is kept between steps, by design.
- Every decision the app makes goes through two functions: `want` (sealed.rs:37) and `hear` (sealed.rs:51).

Test: `the_carried_file_asks_its_host_for_nothing` (sealed.rs:120) loads it with the import check; `the_carried_instance_answers_as_the_engine_does` (sealed.rs:125) runs a scripted run both through the file and through the engine called directly, and asserts every `Told` is equal.

Try it:

```sh
ls -l target/debug/build/dry/*/out/instance.wasm
cargo test -p dry -- the_carried_file_asks_its_host_for_nothing the_carried_instance_answers_as_the_engine_does 2>&1 | grep -E '^test '
```
```text
-rwxr-xr-x 1 kaush staff 375465 Dec 16 00:36 target/debug/build/dry/2753709467ebe308/out/instance.wasm
-rwxr-xr-x 1 kaush staff 375464 Dec 16 00:33 target/debug/build/dry/cc17c354482eaedc/out/instance.wasm
-rwxr-xr-x 1 kaush staff 375463 Dec 16 00:33 target/debug/build/dry/cdb6282f58812903/out/instance.wasm
test instances::sealed::tests::the_carried_file_asks_its_host_for_nothing ... ok
test instances::sealed::tests::the_carried_instance_answers_as_the_engine_does ... ok
```

(Three files because three builds of the app with different settings
each keep their own `OUT_DIR`; the program uses the one of its own build.)

### Stop 29. Two locks: one writer in the program, one runner per state folder

Open `instances/mod.rs:77-85` and `421-426`, `instances/running.rs:76-140`.

Question: the window, the background jobs and the server's thread all change runs. What keeps one change from erasing another, and what keeps two windows from running the same instance twice?

Notice:
- `ONE_WRITER` (mod.rs:85) is a `static Mutex<()>`: it guards no data, only the turn. Every writer takes it: `start` (`start_in`, mod.rs:237), `steer` (mod.rs:266), `heard` (mod.rs:377), `reopen_all` (mod.rs:425). A writer reads the run after taking the turn, so it always starts from the latest.
- It works only inside one program. Two programs on the same folder are kept apart by the second lock: `state/running.lock`, taken with the operating system's `try_lock` (running.rs:136). A second window shows the instances and runs none; it says "Another dry window runs the instances in state: this one shows them, and runs none." (running.rs:137).
- The second window can still **write** (a press, a `--call`). Its writes do not take the first program's `ONE_WRITER`. See section 13 and question 19.

Test: `a_reply_heard_while_a_phone_speaks_keeps_both` (mod.rs:838). Ten rounds; each round a "window" thread hears a model reply while a "phone" thread says new words, each through its own `Files` store on the same folder, as the real window and server thread do. It asserts the phone's words are always kept, and the reply is kept exactly when it was heard first. Without the lock both threads would read the same run, and the one written last would erase the other's turn; that failure was not run here (it needs the lock taken out of the code). `a_second_window_on_the_same_state_runs_no_job` (running.rs:263) proves the file lock.

Try it:

```sh
cargo test -p dry -- a_reply_heard_while_a_phone_speaks_keeps_both a_second_window_on_the_same_state_runs_no_job 2>&1 | grep -E '^test '
```
```text
test instances::running::tests::a_second_window_on_the_same_state_runs_no_job ... ok
test instances::tests::a_reply_heard_while_a_phone_speaks_keeps_both ... ok
```

### Stop 30. The server: the door, the token, the guard

Open `crates/server/src/lib.rs`, `pairing.rs`, `shared.rs`, `guard.rs`, `devices.rs`, `identity.rs`.

Question: how does a device that knows nothing become one the server trusts, and what does every later request prove?

Notice:
- `start` (lib.rs:94) runs actix on its own thread with its own event loop (`serve`, lib.rs:163): one worker, at most 64 connections (`MOST_CONNECTIONS`, lib.rs:60), TLS with the server's own key (rustls, ring).
- The door (pairing.rs:44): one code at a time, 6 of 32 letters (pairing.rs:30), lasting 5 minutes (pairing.rs:33). `try_code` (pairing.rs:90) matches ignoring case, dashes and spaces; after 5 wrong tries it makes a new code with the same deadline; after 20 in all it closes (pairing.rs:36-40).
- The route `pair` (routes.rs:185) holds the door's lock across using up the code **and** adding the device (routes.rs:194-208), so one code can never make two devices.
- The token is 32 random bytes as 64 hex characters; the server keeps only its SHA-256 (`token`, `hash`, pairing.rs:139-149). `guard::device` (guard.rs:30) takes `authorization: Bearer <token>`, hashes it, and finds the device by hash, or refuses with `not_paired` (401).
- `guard::origin` (guard.rs:49): a request carrying an `Origin` that is not `https://<the Host it reached>` is refused with `origin_refused` (403). A request with no `Origin` (curl, the native client) passes.
- `Identity` (identity.rs:33): a self-signed certificate; the pin is SHA-256 of the public key, in curl's `--pinnedpubkey sha256//…` form.
- A device's name is cleaned of control and invisible characters (`clean_name`, devices.rs:74) and is not checked for being unique.

Test: `a_used_code_is_gone` (routes.rs:365), `the_fifth_wrong_code_makes_a_new_one_over_the_wire` (routes.rs:385), `twenty_wrong_codes_close_the_door` (pairing.rs:245), `a_request_without_a_valid_token_is_refused` (routes.rs:443).

Try it (port 8931; stdin held open with a named pipe, since the example stops when its input ends):

```sh
S=$W/server; mkdir -p $S; mkfifo $S/in.fifo
sleep 3600 > $S/in.fifo &                      # keeps the pipe open
target/debug/examples/serve 8931 127.0.0.1 < $S/in.fifo > $S/serve.out 2>&1 &
cat $S/serve.out
```
```text
listening https://127.0.0.1:8931
pin sha256//mko20VD2BsroeoCJsfx1I6n7NNMMJr0LPx0N9nFzwAY=
code WZDKQJ
link https://127.0.0.1:8931/#pair=WZDKQJ&pin=mko20VD2BsroeoCJsfx1I6n7NNMMJr0LPx0N9nFzwAY
check VKFD-PWLS-82DN-X4D4
type: pair, devices, forget <id>, quit
```

```sh
P='sha256//mko20VD2BsroeoCJsfx1I6n7NNMMJr0LPx0N9nFzwAY='; U=https://127.0.0.1:8931
curl -sk --pinnedpubkey $P $U/v1/hello                                   # (-k: the name is not checked; the pin is)
curl -sk --pinnedpubkey 'sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=' $U/v1/hello; echo "curl exit $?"
curl -sk --pinnedpubkey $P $U/v1/instances
curl -sk --pinnedpubkey $P -H 'content-type: application/json' -d '{"code":"ZZZZZZ","device":"curl"}' $U/v1/pair
curl -sk --pinnedpubkey $P -H 'content-type: application/json' -d '{"code":"wzd-kqj","device":"curl check"}' -o $S/paired.json $U/v1/pair
sed -E 's/"token":"([0-9a-f]{8})[0-9a-f]+"/"token":"\1…(64 hex)"/' $S/paired.json      # the token cut short here
curl -sk --pinnedpubkey $P -H 'content-type: application/json' -d '{"code":"WZDKQJ","device":"curl two"}' $U/v1/pair
```
```text
{"protocol":1,"name":"Studio Mac","paired":false,"may_start":false}  [200]
curl exit 90
{"error":"This device is not paired with the server. Pair it with the code the server shows.","code":"not_paired"}  [401]
{"error":"That is not the code the server shows.","code":"wrong_code"}  [401]
[200]
{"token":"a281f5b9…(64 hex)","device":"d1","name":"Studio Mac","protocol":1}
{"error":"No pairing code is open. On the server, choose Pair a device.","code":"code_gone"}  [410]
```

(The `[status]` was printed with curl's `-w '  [%{http_code}]\n'`. Exit 90 is curl's "the public key does not match the pin".)

### Stop 31. The server: routes and the event stream

Open `crates/server/src/routes.rs`, `events.rs`.

Question: what can a paired device do, and how does it learn of changes without asking?

Notice:
- The table (routes.rs:68-83) is the whole surface. Each handler only reads the request and writes the answer; the work is in plain functions below them (`act`, routes.rs:247; `start`, routes.rs:256).
- `act` (routes.rs:247): the device first (guard), then the id checked, then `instances.act_from(action, &sent_by(&device))` (routes.rs:250), which says who: the device's id and its own chosen name. The Mac later shows both as "allowed from …".
- Start is refused by one switch, read twice: here by the route (`Shared::may_start`, shared.rs:69, which asks the `Owner`), and in the app by `ForClients::refused` (clients.rs:73); both read the wish since 2026-12-16.
- A body is JSON, at most 64 KB, whole within 10 s (`read_json`, routes.rs:274; `MOST_BODY`, `MOST_BODY_WAIT`, routes.rs:58-61).
- The stream (`events::stream`, events.rs:211) opens with `retry: 2000` and a `hello` holding every instance whole, then every 250 ms (`TICK`, events.rs:44) runs `next` (events.rs:107): a removed device gets `bye` and the stream ends; a changed start switch sends a new `hello`; a grown `version` sends each changed instance whole (`changes`, events.rs:137); an answer still being written is sent by itself as a `growing` event, without growing `version` (`grown`, events.rs:169); 60 quiet ticks (15 s) send a ping.

Test: `a_removed_device_gets_401_and_its_open_stream_gets_bye` (routes.rs:455), `a_yes_to_another_call_is_stale_and_the_right_one_is_allowed` (routes.rs:473), `a_body_that_never_arrives_is_too_slow` (routes.rs:550).

Try it (the token from stop 30 in `TOK`; `A="authorization: Bearer $TOK"`; output as printed, the one instance's JSON trimmed):

```sh
curl -sk --pinnedpubkey $P -H "$A" $U/v1/instances
curl … -d '{"words":"Hi from curl"}'        $U/v1/instances/i1/say
curl … -d '{"call":"call-9","yes":true}'    $U/v1/instances/i1/allow
curl … -d '{"call":"call-1","yes":true}'    $U/v1/instances/i1/allow
curl … -d '{}'                              $U/v1/instances/i1/again
curl … -d '{"engine":"helper"}'             $U/v1/instances
curl … -H 'origin: https://evil.example' -d '{}' $U/v1/instances/i1/stop
curl … -H 'content-type: text/plain' -d 'hi'     $U/v1/instances/i1/say
curl … -d '{}' "$U/v1/instances/..%2Fx/stop"
head -c 70000 /dev/zero | tr '\0' a | curl … --data-binary @- $U/v1/instances/i1/say
curl -sk --pinnedpubkey $P -H "$A" $U/hello
```
```text
{"instances":[{"id":"i1","name":"first","engine":"helper","folder":"scratch","doing":{"state":"asking"},"last":"I will list it.","asks":{"id":"call-1","name":"shell","with":{"command":"ls"}},"turns":3,"version":1}],"may_start":false}  [200]
{"done":"Said."}  [200]
{"error":"That question is no longer the one waiting.","code":"stale"}  [409]
{"done":"Allowed."}  [200]
{"done":"Tried again."}  [200]
{"error":"Starting an instance from another device is switched off on the server.","code":"start_off"}  [403]
{"error":"A page of https://evil.example may not use this server.","code":"origin_refused"}  [403]
{"error":"Send the body as JSON, with content-type: application/json.","code":"bad_request"}  [400]
{"error":"../x is not an instance id: an id is 1 to 40 of a-z, 0-9 and -.","code":"bad_request"}  [400]
{"error":"The body is larger than 64 KB.","code":"too_large"}  [413]
{"error":"This server has no such route. Routes start with /v1/.","code":"not_found"}  [404]
```

Then the stream, one more word while it is open, and the device removed on the server:

```sh
curl -skN --pinnedpubkey $P -H "$A" --max-time 20 $U/v1/events > $S/events.txt &
curl … -d '{"words":"one more"}' $U/v1/instances/i1/say
echo 'forget d1' > $S/in.fifo
curl -sk --pinnedpubkey $P -H "$A" $U/v1/instances
cut -c1-220 $S/events.txt      # the data lines cut further here, marked …
```
```text
{"done":"Said."}
{"error":"This device is not paired with the server. Pair it with the code the server shows.","code":"not_paired"}  [401]
retry: 2000

event: hello
data: {"protocol":1,"name":"Studio Mac","may_start":false,"instances":[{"instance":{"id":"i1","name":"first",…

event: instance
data: {"instance":{"id":"i1","name":"first","engine":"helper","folder":"scratch","doing":{"state":"waiting"},…,"version":5},…

event: bye
data: {"error":"This device was removed on the server.","code":"not_paired"}
```

(The fixture's `doing` is `waiting` after the yes above: `Still::act` clears
the question on a matching yes, instances.rs:377-379. The example's own
comment, examples/serve.rs:18-19, says its run "never moves"; that is not
quite so.)

### Stop 32. The client crate

Open `crates/client/src/lib.rs` (its drawing), `pinned.rs`, `connect.rs`, `pairing.rs`, `remote.rs`, `threads.rs`, `actions.rs`, `calls.rs`.

Question: how does a device trust a server that has no certificate authority, and how does it keep a live copy of the server's instances?

Notice:
- `Pinned` (pinned.rs:50) is the `TrustManager` you wrote yourself: it compares SHA-256 of the server's public key with the pin (pinned.rs:94-106) and still checks the handshake signature (pinned.rs:108-124), which proves the server holds the private half. `Learn` (pinned.rs:59) accepts the first key and records it, for the typed path.
- `connect.rs` plugs the verifier into the HTTP client by a chain of connectors (connect.rs:113), because ureq has no setting for it. Every agent: https only, no redirects, no proxy, 10 s to connect, 45 s per read (connect.rs:103-110). The 45 s is three missed pings, never a limit on a model.
- A key that differs becomes its own sentence, `KEY_DIFFERS` (connect.rs:62; `handshake_failed`, connect.rs:236-244).
- Pairing two ways (pairing.rs:1-21): `pair(invite, name)` with the pin from the link; or `look(address, port)` → `Looked`, the person compares `check()`, `confirmed()` makes a `Confirmed`, and only that is taken by `pair_typed` (pairing.rs:144). The type makes the "words match" step impossible to skip in code.
- `Remote` (remote.rs:37) implements `Instances` with two threads: listen (`threads::listen`, threads.rs:77) reads the stream into the mirror and reconnects after 1, 2, 4, 8, then 15 s (`wait_before`, threads.rs:67); send (`threads::send`, threads.rs:104) posts each action from the outbox. `act` answers "Sent." at once (remote.rs:132-141); a refusal arrives later as a note.
- `Mirrored::change` (remote.rs:192) is the one place the mirror changes; when its version grew it sends `()` on the channel the app gave (`start_telling`, remote.rs:62), after letting go of the lock.

Differs from the design: the design names the file `crates/app/src/remote/pinned.rs`; the client is its own crate, `crates/client` (as the plan's "Where it stands" says).

Test: the whole crate against a real server in the same process, `crates/client/tests/against_a_server.rs`.

Try it:

```sh
cargo test -p dry-client --test against_a_server -- --nocapture 2>&1 | grep -E '^test |test result'
```
```text
test a_wrong_pin_refuses_to_connect ... ok
test pairing_with_an_invite_gives_a_token ... ok
test an_id_that_cannot_be_one_is_refused_before_sending ... ok
test a_wrong_code_is_the_servers_own_sentence ... ok
test the_typed_path_learns_the_pin_the_server_reports ... ok
test pair_typed_needs_a_confirmed_look ... ok
test stopping_a_remote_ends_its_threads_at_once ... ok
test a_stale_yes_lands_as_a_note ... ok
test a_far_instance_is_tried_again_on_its_server ... ok
test an_action_to_a_stopped_server_says_maybe_not_sent ... ok
test a_remote_given_a_channel_is_told_of_each_change_and_closes_it_when_stopped ... ok
test a_remote_mirrors_the_server_and_its_actions_reach_it ... ok
test act_after_removed_is_refused_not_sent ... ok
test forgetting_the_device_on_the_server_removes_the_link ... ok
test a_stopped_server_is_lost_and_found_again_without_pairing ... ok
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.18s
```

And the app's own client tools against the example server of stop 30 (a new code opened with `echo pair > $S/in.fifo`):

```sh
mkdir -p $W/client && cd $W/client
$B --call look_at_server '{"address":"127.0.0.1:8931"}'
$B --call pair_with_server '{"code":"<the new code>"}'
ls -l state/client/server.json | awk '{print $1}'
echo devices > $S/in.fifo; tail -1 $S/serve.out
$B --call say_to_instance '{"id":"i1","words":"hi"}'; echo "exit $?"
$B --call disconnect
```
```text
Studio Mac at 127.0.0.1:8931 shows the check words VKFD-PWLS-82DN-X4D4. Give its code only if its own screen shows the same.
paired with Studio Mac at 127.0.0.1:8931: its instances are shown
-rw-------
d1 dry on a computer paired 1797399965 seen 1797399965
i1: no instance by that id
(This acted on this machine's own instances, not on the server this app is paired with.)
exit 1
disconnected: the instances shown are this app's own
```

(Rerun on 2026-12-16 after the fixes, against port 8933; before them the
mode was `-rw-r--r--` and there was no line in brackets.)

Two things to see here. The token file is owner-only (`-rw-------`,
`keep_paired` writes it with `write_private`, connect/mod.rs:311; test
`what_was_paired_is_kept_readable_by_this_user_only`, connect/mod.rs:420),
like the server's key and device list. And `--call` steers the instances
kept in this folder even while paired: `tools::call` (tools.rs:57) always
uses `Kept`, so the far `i1` is not found; `call_from_terminal` now says so
after the result when the folder is paired and the tool is one of the five
instance tools (`acted_here`, connect/mod.rs:297; main.rs:407). Only the
window uses the far server.

After `forget d1` and pairing again, the device is `d2`, not `d1` again
(same run): ids are never given twice (section 16, question 17).

Stop the server (only the two processes started above):

```sh
echo quit > $S/in.fifo; kill %1; tail -1 $S/serve.out      # %1: the `sleep` holding the pipe
```
```text
stopped
```

### Stop 33. The app as a server

Open `crates/app/src/serve/mod.rs`, `clients.rs`, `devices.rs`, `identity.rs`, `store/shelf.rs`, `network.rs:36-140`, `wake.rs`.

Question: how does a server thread, which cannot touch the window, change instances and make the window run the next step?

Notice:
- The person's wish is a document, `server/wish.json` (`WISH`, network.rs:36; `Wish`, network.rs:43): `on`, `port` (8443), `name`, `may_start` (off), `may_answer` (on unless switched off, network.rs:55, 67), `pairing` (when "Pair a device" was opened). The tools only write the wish (`switch`, network.rs:84; `pairing`, 103; `allow_starting`, 120; `allow_answering`, 131).
- `serve::keep_up` (serve/mod.rs:145) runs at every reload and makes the server agree with the wish: `moves` (serve/mod.rs:96) decides `Start`, `Stop`, `OpenCode`, `CloseCode` from the wish and `Held` (since 2026-12-16 there is no `AllowStart`: the server asks `ForClients` for the start switch each time, through the `Owner` seam, shared.rs:33; and a new port or name while listening is `Stop` then `Start`, serve/mod.rs:103-115); `make` (serve/mod.rs:166) does them. A start that failed is not tried again until the wish changes (serve/mod.rs:109-112).
- `listen` (serve/mod.rs:212) builds the server from three parts: the kept identity (`identity::kept`, identity.rs:26), `ForClients` and `KeptDevices`, both given the same `Shelf` and the same wake channel.
- `ForClients` (clients.rs:46) opens the store from the shelf **for each call** (`with_kept`, clients.rs:61), so it never shares the window's store across threads. `act_from` (clients.rs:106): the person's switches first (`refused`, clients.rs:73-83: starting off, or answering off), then `Kept::act_from`, then `wake.send(())` (clients.rs:116).
- `KeptDevices` (devices.rs:51) keeps `server/devices.json` written owner-only (devices.rs:154-157) and wakes the window after a pairing or a removal (devices.rs:75-83). `seen` goes to its own `seen.json` (devices.rs:110-118), so a reconnect does not rewrite the device list.
- `reload_when_woken` (wake.rs:26): a window-thread task that waits on the channel on a background thread (wake.rs:34) and reloads (wake.rs:39-43). Several wakes at once are one reload (`wait`, wake.rs:52). It ends when every sender is dropped.

The module comment once said the window is woken "after every action, taken or refused"; a refusal by a switch returns before the wake. Fixed 2026-12-16: the comment now says a switch refusal wakes nothing. Also new: when wrong codes change the door (the 5th, 10th, 15th, and the close at the 20th) the server tells its `Owner` (`code_changed`, called at routes.rs:200-202), and `ForClients` wakes the window (clients.rs:145-148), so the pairing card shows the new code at once.

Test: `a_paired_client_sees_an_instance_and_its_words_reach_the_kept_run` (serve/mod.rs:324), section 11.

Try it:

```sh
cargo test -p dry serve:: 2>&1 | grep -E 'test result'
```
```text
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 140 filtered out; finished in 0.15s
```

### Stop 34. The app as a client

Open `crates/app/src/connect/mod.rs`, `network.rs:154-422`, `state.rs:220-275`, `main.rs:481-537` and `670-684`.

Question: one switch decides whether the pages show this machine's instances or a far server's. Where is it, and who flips it?

Notice:
- `Showing` (connect/mod.rs:67) is a `Global` with `far: Option<Far>` and `failed`. `Showing::far()` (connect/mod.rs:89) is the only question anyone asks; `main::with_steered` (main.rs:689) asks it and hands the pages and tools either the far `Remote` or `Kept`.
- The tools only write files: `client/server.json` (the pairing, with the token) and `client/looked.json` (connect/mod.rs:57-60). `keep_up` (connect/mod.rs:155) at each reload compares what is shown, what is paired, and what failed last, through `switch` (connect/mod.rs:142): `Stay`, `Connect`, `Leave`, or `Move` (leave the old, connect to the new at once).
- `connect` (connect/mod.rs:186) starts the `Remote` with a wake channel and `reload_when_woken`, as the server side does. A server that cannot be reached is kept in `failed` and not tried again until the pairing changes (connect/mod.rs:145).
- `impl Steered for Remote` (connect/mod.rs:97): `may_start` is the server's switch from its hello; a start names no model and no folder, since the server picks its own (connect/mod.rs:102-110). `answered_by` is not given, so the phone never shows "allowed from"; only the Mac does.
- The instances **kept here** keep running while a far server's are shown: `load_from` reads them separately from what it shows (state.rs:250-251), and `reload` hands those to `keep_going` (main.rs:660). Test: `the_instances_kept_here_keep_running_while_connected_to_another_server` (state.rs:617).
- Every card's words are in `network.rs`: `server_card` (network.rs:248), with the line "They may answer an instance's questions too: a yes from a device runs the command on this machine." (network.rs:265) and the "Answer only here" button (network.rs:281); `connection_card` (network.rs:325) with one sentence per `Link` state (network.rs:333-339).

Found while reading, fixed 2026-12-16: a list of tool names, `OVER_THE_NETWORK`, was meant to send network presses to a background thread, but the pages never call those tools by name: the connect, look and pair boxes are forms, and every form sends `save_data` (core `ui/fill.rs:253`). So the press ran on the window's thread. Now one function, `connect::press::over_the_network` (press.rs:31), names a press that talks to another machine, from the tool name **or** the form's place (`connect` with a link: "Connecting…"; `connect` with an address: "Looking at the server…"; `looked`: "Pairing…"). `make` (main.rs:481) sends those to `over_the_network` (main.rs:504): the connection card shows the words at once (`Showing.working`, `connect::working`, connect/mod.rs:216; `connection_card`, network.rs:325), the work runs on a background thread, and the result reloads the window. Test: `every_press_that_talks_to_another_machine_is_found_on_the_pages` (press.rs:82) reads the real pages; `the_connection_card_says_what_a_press_is_doing_while_it_runs` (network.rs:590). On the simulator: `/private/tmp/claude-501/s/951876630781/scratchpad/fix/shots/3-connecting.png` (a link to an address that never answers: "Connecting…"), then `2-connected.png` (connected, no relaunch).

Test: `what_is_paired_decides_what_is_shown` (connect/mod.rs:360), `pairing_with_a_second_server_shows_it_at_once` (connect/mod.rs:368), `a_server_that_could_not_be_reached_is_not_tried_again_until_the_pairing_changes` (connect/mod.rs:375).

Try it: stop 32's `look_at_server`, `pair_with_server` and `disconnect` are these tools.

### Stop 35. The browser twins: same steps, different doing

Open `crates/app/src/web/running.rs:1-24`, `web/worker.rs:1-19`, `web/sealed_in_page.rs:1-36`, `web/fetch.rs:1-23`.

Question: a page cannot block, has no threads, no disk, no shell. What did the browser have to supply so the same `jobs` and `heard` run there?

Notice the table the code carries (web/running.rs:11-17), quoted:

| step | desktop (`instances/running.rs`) | browser page (`web/running.rs`) |
|---|---|---|
| at the start | `begin`: take the state's lock, reopen the runs | `begin`: reopen the runs |
| after a reload | `keep_going`: `jobs(wholes, busy)` | `keep_going`: `jobs(wholes, busy)`, the same |
| do one job | `OnThisMachine::work` on a background thread (it blocks) | `InPage::work`, awaited on the page's own thread (`fetch` does not block) |
| it came back | `came_back`: `heard`, not busy, `reload` | `came_back`: `heard`, not busy, save the store, `reload` |
| the app quits | stop every job still running, and start none | nothing: a page that closes closes its connections |

And the worker's (web/worker.rs:7-11): the model by HTTP on a thread vs the page's `fetch`; file tools on a disk folder vs a folder kept as one document `folders/<id>/files.json`; the terminal after asking vs absent.

- The browser runs the carried file itself (`Sealed::open`, sealed_in_page.rs:62): it compiles the bytes, refuses a file that imports anything (sealed_in_page.rs:65-68), and makes an instance with an empty import object. The three calls cross the seal as on the desktop (`step`, sealed_in_page.rs:83).
- What a page lacks: a per-step budget (a page cannot stop code it runs, sealed_in_page.rs:27-31), a lock between two tabs (web/running.rs:19-21), and keys (`fetch::send` refuses an endpoint with a key, fetch.rs:63-66). A job whose run now wants something else is stopped as on the desktop, by the browser's own flag, an `AbortSignal`: its model call is cut off (web/running.rs:7-9, fetch.rs:53).
- `InPage` has no trait: its `work` is `async`, and `Worker::work` blocks (web/worker.rs:17-19).

Test: `the_browser_and_the_engine_give_the_same_told` (sealed_in_page.rs:155), `the_terminal_is_not_a_tool_of_a_page` (web/worker.rs:136). These run in headless Chrome (`cargo test-browser`); they were not run for this walkthrough.

### Stop 36. The phone

Open `crates/app/ios/README.md`, `Info.plist`, `build-sim.sh`, `crates/app/src/keyboard.rs`, `crates/app/src/view.rs:80-101`, `crates/app/src/state.rs:46-57`, `crates/app/src/host.rs:20-70`.

Question: what is different about the same app on an iPhone?

Notice:
- No Xcode project. `build-sim.sh` builds `cargo build -p dry --target aarch64-apple-ios-sim --release` (build-sim.sh:19), puts the program and `Info.plist` into `target/ios-sim/dry.app`, and signs it ad hoc (build-sim.sh:32). `Info.plist` has `NSLocalNetworkUsageDescription` (Info.plist:36-37). A real phone needs signing, which is not set up (README).
- The state folder: at start the phone's program moves into its own `Documents` folder (`start_in_the_apps_own_folder`, state.rs:52; called at main.rs:134), so `state/` is `Documents/state`.
- What the phone cannot do is said once, in `host.rs`: it does not serve (`CANNOT_SERVE`, host.rs:28-29), runs no instance itself (`CANNOT_RUN_HERE`, host.rs:42-43), and pairs as "dry on a phone" (host.rs:70-71). `main` does not begin the server on iOS (main.rs:177-178).
- The keyboard (keyboard.rs:1-22): the phone shows its keyboard only for a box that answers "how long are your words?" (`text_length_utf16`). The component library's box never answers it, since a Mac and a browser never ask. So every box is drawn with `Answers` laid over it (`typed_into`, keyboard.rs:34; `answers`, keyboard.rs:41): registered after the library's handler, it is the one the phone talks to; it passes every question on and answers the length itself (keyboard.rs:76-79). Used by `elements.rs:381`, `elements.rs:518`, `elements.rs:566`, `components/input/mod.rs:69`.
- The safe area: `covered` (view.rs:94-96) is what the phone draws over the window (the clock at the top, the home bar at the bottom); `room` (view.rs:80) takes it off the space the page lays out in. On a Mac and in a browser it is nothing (view.rs:98-101).

Test: `an_accented_letter_counts_one_and_an_emoji_two` (keyboard.rs:168). The rest was shown by eye in the simulator, not by a test.

What was shown in the simulator (screenshots taken during the night, not
copied here; the names are the ones given when they were taken):

- `/private/tmp/claude-501/s/951876630781/scratchpad/ios/03-link-focused-typing-not-shown.png`: before the keyboard wrapper, a tapped box got focus and no keyboard.
- `/private/tmp/claude-501/s/951876630781/scratchpad/ios2/02-keyboard-shows-link-field.png`, `03-typed-hello.png`, `05-link-pasted.png`: after it.
- `/private/tmp/claude-501/s/951876630781/scratchpad/ios2/08-relaunched-connected-instance-card.png`, `09-message-typed.png`, `10-message-sent-box-cleared.png`: the server's instance on the phone, a message sent.
- `/private/tmp/claude-501/s/951876630781/scratchpad/ios/06-after-yes.png`: a yes from the phone.
- `/private/tmp/claude-501/s/951876630781/scratchpad/ios2/11-after-safe-area-instance-page.png`: the page inside the safe area.
- `/private/tmp/claude-501/s/951876630781/scratchpad/ios2/13-after-removed-line.png`: the device removed on the server.
- `/private/tmp/claude-501/s/951876630781/scratchpad/ios2/06-after-connect-press-shows-not-connected.png` and `14-after-reconnect-press-shows-here-until-relaunch.png`: by their names, a Connect press that did not show the server until the app was started again. Looked at for this walkthrough: number 14 shows the home page with "No instances yet" and the "Connect to a server" card. The cause was not found by reading (section 15).

The server log beside them (`ios2/server.log`) shows the phone paired as
`d1 dry on a phone`, then `forgot d1`.

## 11. One message from a phone, paused at every hop

A paired client sends "Hi from the phone" to `helper-1`, an instance kept
on the server's machine. Below, each hop is where a debugger would stop:
the function, the file and line, the thread, and what is in hand.

The test that does hops 1 to 6 for real, with a real server, a real
client and a real state folder, but no window, is
`a_paired_client_sees_an_instance_and_its_words_reach_the_kept_run`
(serve/mod.rs:324). Its key assertions:

```rust
assert_eq!(remote.list()[0].id, "helper-1");
let said = remote.act(Action::Say { id: "helper-1".into(), words: "Hi from the phone".into() });
assert_eq!(said, Ok("Sent.".into()));
within("the words are in the kept run", &|| kept_last() == "Hi from the phone");
within("the window was woken", &|| woken.try_recv().is_ok());
```

Hops 7 and 8 (the window running the step) are what the live test of
stop 25 does without a window; hops 9 to 11 (the change coming back to
the client) are `a_remote_mirrors_the_server_and_its_actions_reach_it`
(client tests, line 118), against the fixture. No single test does all
eleven with a window; section 15 says so.

1. **Client, the caller's thread.** `Remote::act` (remote.rs:132). In hand: `Action::Say { id: "helper-1", words: "Hi from the phone" }`. `post_for` (actions.rs:35) checks the id can be one; the mirror is not `Removed` (remote.rs:134); the action goes into the outbox channel (remote.rs:137). Returns `Ok("Sent.")` at once.
2. **Client, thread `dry-client-send`.** `send` (threads.rs:104) takes it from the outbox; `send_one` (threads.rs:118) → `post_for` gives `Post { path: "/v1/instances/helper-1/say", body: {"words":"Hi from the phone"} }`; `calls::post` (calls.rs:34) adds `authorization: Bearer <64 hex>` and sends over the pinned agent. On a new connection `PinnedTls::connect` (connect.rs:151) runs the handshake, and `Pinned::verify_server_cert` (pinned.rs:94) compares the key's hash with the saved pin.
3. **Server, the actix worker thread.** The table (routes.rs:68) → `post_say` (routes.rs:131) → `read_json::<Words>` (routes.rs:274): JSON, under 64 KB, within 10 s. Then `act` (routes.rs:247): `guard::device` (guard.rs:30) checks the origin rule and finds `Device { id: "d1", name: "phone", … }` by the token's hash; `instance_id` (remote/mod.rs:147); `shared.instances.act_from(Say{…}, &Who::Device { id: "d1", name: "phone" })` (routes.rs:250).
4. **Server, same thread, in the app's code.** `ForClients::act_from` (clients.rs:106): no switch refuses a `Say` (clients.rs:73-83); `with_kept` (clients.rs:61) opens the state from the shelf, a store of this thread's own; `Kept::act_from` (kept.rs:116) → `act_as(…, who)` (kept.rs:54) → `steered` (kept.rs:66): the instance exists.
5. **Same thread, the write.** `steer` (mod.rs:266) waits for the writer's turn (`one_writer()`, mod.rs:267, on `ONE_WRITER`, mod.rs:85), reads `helper-1` inside it, `told` (mod.rs:302) asks the sealed file (`sealed::hear`, mod.rs:311; a fresh interpreter, sealed.rs:61-67) what the run becomes with `Heard::Said(…)`, and `write` (documents.rs:96) puts the counter, `run.json`, `instance.json`. In hand: `"helper-1: said"`. The lock is let go as `steer` returns.
6. **Same thread, the wake.** `self.wake.send(())` (clients.rs:116); the handler answers `{"done":"helper-1: said"}`, 200 (`answer`, routes.rs:309). The client's send thread reads 2xx (`answered`, actions.rs:66) and does nothing more: the change will come by the stream.
7. **App, the window's thread.** The task of `reload_when_woken` (wake.rs:26) was waiting on a background thread (wake.rs:34); it gets the word, takes any others already sent, and calls `reload` (wake.rs:39-43 → main.rs:618). `read_and_keep_up` (main.rs:670) reads everything; `keep_going` (main.rs:660 → running.rs:144) asks `jobs` (mod.rs:450): `helper-1` now waits for the model, not busy, so `Job { id: "helper-1", agent, waits_for: Want::Model(request) }`.
8. **App, a background thread.** `OnThisMachine::work` (worker.rs:46): `Http::new(stop).send(&agent.endpoint, request, …)` (worker.rs:52-53) to the model server. No time limit. In hand when it returns: `Heard::Replied { status: 200, body: "<the model's JSON>" }`.
9. **App, the window's thread again.** The `cx.spawn` task (running.rs:167-171) gets it and calls `came_back` (running.rs:188): `heard` (mod.rs:377) takes `ONE_WRITER`, checks the run still wants exactly that request (mod.rs:395), asks the sealed file what the reply makes of the run, and writes. Then `reload`, which may start the next job (a tool, or nothing if the model only replied).
10. **Server, the stream of the phone's device.** Every 250 ms `next_chunk` (events.rs:226) wakes and calls `next` (events.rs:107): still paired; `instances.version()` is `ForClients::version` → `Kept::version` → the counter (`highest_version`, documents.rs:109), which grew at hops 5 and 9. `changes` (events.rs:137) lists, finds `helper-1` at a new version, opens it whole, and sends `event: instance` / `data: {"instance":{…},"run":{…}}` (`frame`, stream.rs:51).
11. **Client, thread `dry-client-listen`, then the window.** `listen_once` (threads.rs:125) reads the bytes; `Reader::feed` (stream.rs:87) gives `("instance", "<json>")`; `give_to_mirror` (threads.rs:168) → `Event::read` (remote/mod.rs:295) → `Mirrored::change` (remote.rs:192) → `Mirror::heard` (mirror.rs:68) replaces `helper-1` (`replace`, mirror.rs:135) and the mirror's version grows; the lock is let go and `()` goes on the channel the app gave (`start_telling`, remote.rs:62, from `connect::connect`, connect/mod.rs:186). On the client app's window thread, `reload_when_woken` reloads; `with_steered` hands the pages the `Remote`, whose `list` and `open` read the mirror (remote.rs:120-130). The phone shows the model's words.

What is in the state folder after hop 9, from the Mac's side: the run with
the phone's words and the model's reply; `answered_by` unchanged (a `Say`
is not an answer); the version two higher.

---

## 12. How to add things without touching old code, part two

### A new client action: `Action::Again`, as it was added

"Try again" for an instance on a far server touched exactly these places,
each one line or one arm, and no other code changed shape:

1. The action: `Again { id }` in `Action` (core instances.rs:172).
2. The fixture's answer (instances.rs:360), so server and client tests can use it.
3. The route: one line in the table (routes.rs:80), its handler `post_again` (routes.rs:152-157), and the route table comment (routes.rs:14). Not at first in `remote/mod.rs:8-20`: that table was missed (it has the row now, at line 19).
4. The client: one arm in `post_for` (actions.rs:49-52) and its table row (actions.rs:9).
5. The app's `Kept`: one arm in `act_as` (kept.rs:59) to `Steer::Again`, and its table row (kept.rs:14). `Steer::Again` and `again` (mod.rs:140, 334) already existed for the window.
6. The tool `retry_instance` (tools.rs:896) acts `Action::Again`, so the same button works here and far.
7. The page: the panel's retry button (`ui/components/instance-panel.md`, `call: retry-instance`), shown only when `retry` has words (`ui/objects/instance.md`; `shown::panel`, shown.rs:86).
8. Tests at each layer: `again_reads_back_from_json_unchanged_and_still_takes_it` (core), `again_and_shorten_are_routes_that_reach_the_instances` (routes.rs:489), `each_action_becomes_its_route_and_body` (actions.rs:114), `a_far_instance_is_tried_again_on_its_server` (client tests:139), `again_through_the_seam…` (kept.rs:355).

Because `Action` is an `enum` and every `match` on it names every arm, the
compiler lists each place a new action must be handled: `act_as`,
`post_for`, `Still::act`. Nothing is forgotten silently.

### A new page object fed live

Live objects are the ones the app fills while it runs (`instances`,
`instance`, `turns`, `question`, `server`, `connection`, …).

1. The object file in `ui/objects/<name>.md` with `## source` `- app`, and the fields it has (as `question.md`).
2. One arm in `live::records` (live.rs:70, the match at 78-166) that returns its records from `Now`.
3. If what it needs is not in `Now` (live.rs:26-55), add it there and fill it in `state::load_from` (state.rs:220).
4. A component in `ui/components/` that lays it out, and a line in the page.
5. If it takes input, one arm in `live::save` (live.rs:174) that turns the form into a tool call.

### A new kind of host

The browser twin shows what a host must supply for instances to run there:

| it must supply | the desktop's | the browser's |
|---|---|---|
| a store | `Files` or `Sqlite` | `Saved` over the page's storage |
| one slow thing at a time | `OnThisMachine: Worker` | `InPage` (async, no trait) |
| a model transport | `dry_agent::transport::Http` | `web/fetch.rs` |
| a folder for file tools | `DiskFolder` in `state/folders/<id>` | `MemoryFolder` kept as `folders/<id>/files.json` |
| the sealed step | `dry_agent::Sealed` (interpreter, with a budget) | `web/sealed_in_page.rs` (the browser's own, no budget) |
| a loop that starts jobs after each reload | `instances/running.rs` | `web/running.rs` |
| what it cannot do, in words | `host.rs` constants | `host.rs` constants under `cfg(target_family = "wasm")` |

`instances::jobs` and `instances::heard` are the same code on both: a
new host writes the table's right column and calls those two.

### A new switch on the server

As `may_answer` was added:

1. A field in `Wish` with a serde default for old files (network.rs:55, 67), and a setter (`allow_answering`, network.rs:131).
2. A tool that calls the setter (`allow_answering`, tools.rs:1011).
3. The rule, in one place: `ForClients::refused` (clients.rs:73-83), read live at each action, so no server restart and no `Move`.
4. The card's words and its two buttons (`server_card`, network.rs:248-289).
5. A test (`clients.rs` tests from 151; network.rs:533).

A switch the **server crate** must also know (as `may_start`, which the
hello carries) needs one more method on `Owner` (shared.rs:33), answered by
`ForClients` from the wish, and the `hello` event (events.rs:99-101). The
server keeps no copy of it.

---

## 13. What can go wrong, part two, and what the person sees

Grouped by where it happens. "Told to" says who reads it.

### Pairing (told to the device)

| sentence | cause | where |
|---|---|---|
| "No pairing code is open. On the server, choose Pair a device." (410) | no code open, or it was used | pairing.rs:92 |
| "That code ran out: a code lasts 5 minutes. On the server, choose Pair a device again." (410) | 5 minutes since it was opened | pairing.rs:96 |
| "That is not the code the server shows." (401) | a wrong code | pairing.rs:115 |
| "That is not the code the server shows. After 5 wrong tries it shows a new one." (401) | the 5th wrong code; the server now holds a new one | pairing.rs:113 |
| "Too many wrong codes. On the server, choose Pair a device again." (410) | the 20th wrong code in all | pairing.rs:108 |
| "This is not the server you paired with: its key differs. If that server was made new, pair again." | the pin does not match | connect.rs:62, 236-244 |
| "<address> answered without showing a key." | `look` met no certificate | pairing.rs:137 (client) |
| "Look at a server by its address first: its check words come before its code." | pair by code without a look | connect/mod.rs:268 |
| `"typed": write the address the server shows, such as 192.168.1.20:8443` | an address without a port | connect/mod.rs:322 |
| "The server could not make random bytes. Try again." (500) | the system's random source failed | shared.rs:89 |

### Tokens, the guard, the body (told to the device)

| sentence | cause | where |
|---|---|---|
| "This device is not paired with the server. Pair it with the code the server shows." (401) | no token, or one the server does not know | guard.rs:32 |
| "A page of <origin> may not use this server." (403) | a browser page of another site | guard.rs:60 |
| "Send the body as JSON, with content-type: application/json." (400) | another content type | routes.rs:276 |
| "The body does not read: …" (400) | not the message expected | routes.rs:279 |
| "The body did not arrive within 10 seconds." (408) | a slow or stalled sender | routes.rs:288 |
| "The body is larger than 64 KB." (413) | too large | routes.rs:299 |
| "<id> is not an instance id: …" (400) | an id that could change the path | remote/mod.rs:150 |
| "This server has no such route. Routes start with /v1/." (404) | a wrong path | routes.rs:174 |
| "No instance has the id <id>." (404) | gone, or never there | routes.rs:228 |

### The door the person controls (told to the device)

| sentence | cause | where |
|---|---|---|
| "Starting an instance from another device is switched off on the server." (403) | the start switch is off | routes.rs:259, clients.rs:76 |
| "Answering an instance's question from another device is switched off on the server." (403, code `answer_off`) | "Answer only here" | clients.rs:79 |
| "<id>: that question is no longer the one waiting, so the answer was not given." (409, code `stale`) | a yes for a call that no longer waits | mod.rs:293, kept.rs:78-81 |
| "The app's state could not be opened: …" (500) | the store would not open on the server's thread | clients.rs:112 |

### The stream and the link (told to the device, on its connection card)

| what the person sees | cause | where |
|---|---|---|
| "Connecting to <address>." | the client started, no hello yet | network.rs:335 |
| "Connected to <name> at <address>: the instances shown are its own." | a hello arrived | network.rs:336 |
| "The connection to <address> was lost: <why> It is tried again by itself." | the stream ended or 45 s passed with nothing | network.rs:337; threads.rs:143, 147 |
| "Nothing answers at <address>. Is the server switched on there?" | refused or unreachable | calls.rs:58-61 |
| "<address> did not answer in time." | a read or connect timed out | calls.rs:56 |
| "<address> removed this device. Disconnect, then pair again to come back." | `bye` or a 401 | network.rs:338; events.rs:111 |
| "This device was removed on the server: pair it again." | an action after removal, refused before sending | remote.rs:135 |
| "Maybe not sent: <why> The server's list shows whether it was done." | the answer to an action never came | actions.rs:100 |
| "Could not reach <name>: <why> Connect again to try once more." | the `Remote` could not even start | connect/mod.rs:236 |

### The app's own state (told to the person; most only on the terminal)

| sentence | cause | where |
|---|---|---|
| "Another dry window runs the instances in state: this one shows them, and runs none." | a second app on the same folder | running.rs:137 (terminal only) |
| "<id>: what came back was not kept: …" | `heard` failed (the store would not write) | running.rs:199-203 (terminal, and the notices) |
| "No model to ask: fill in A model to ask on the home page, named local, or make the file models/local.md …" | no endpoint file | host.rs:99, 109, kept on the card |
| "<id> still cannot start: …" | Try again with the file still missing | mod.rs:338 |
| "<id> cannot start, so it cannot hear that: …" | words to an instance with no agent | mod.rs:309 |
| "<id>: <what the sealed file said>" and the card "Failed: …" | the sealed step broke or ran out of budget | mod.rs:317, 415; shown.rs:71 |
| "<name>: not an engine this app carries (helper)" | a wrong engine name | mod.rs:486 |
| "the server: Port 8443 is in use by another program. Pick another port, or stop that program." | the port is taken; the card says "It could not start: …" | lib.rs:202; network.rs:254 |
| "no device is let in: …" | `devices.json` does not read: every token is refused | serve/devices.rs:67 (terminal only) |
| "state not read again: …" | a reload could not open the store | wake.rs:41, running.rs:125, 205 |

Lines that say "terminal only" go to `report` (main.rs:703): standard error
on the desktop, the console in a browser. On the phone nobody reads them.

---

## 14. Security, as built

The design's threat table (design-server.md:241-262), re-stated against the
code. "Shown" means an attack or request was run against a real server
for this walkthrough (stop 30, 31 and below) or by a test; "reasoned"
means read, not run.

| who | could try | the rule, as built | where | shown or reasoned |
|---|---|---|---|---|
| anyone on the Wi-Fi, no token | read or steer | every route but hello and pair needs a known token | guard.rs:30-37 | shown: 401 in stop 30 |
| the same | guess a code | one code, 5 min, single use; 5 wrong make a new code, 20 close the door | pairing.rs:90-116 | shown: 20 wrong tries over the wire, then 410 (below) |
| two devices with one code | get two tokens | the door's lock is held across using up the code and adding the device | routes.rs:194-208 | reasoned; `a_used_code_is_gone` (routes.rs:365) |
| a man in the middle | pretend to be the server | native client: the key pin plus the real signature check | pinned.rs:94-124 | shown: curl with a wrong pin exits 90; `a_wrong_pin_refuses_to_connect` |
| a leaked token | steer | header only, never in a path; the server keeps SHA-256 of it | pairing.rs:139-149; calls.rs:11 | reasoned |
| a lost phone | steer, say yes | remove it on the Mac: next request 401, open stream `bye` within a tick | events.rs:109-113; devices.rs (server) | shown: stop 31 |
| a page in the Mac's browser | POST an action | no cookies; no CORS headers; a foreign `Origin` is 403 | guard.rs:49-68 | shown: 403 in stop 31; `a_preflight_gets_no_cors_headers` (routes.rs:578) |
| DNS rebinding | call under another name | not caught by the Origin rule (guard.rs:17-21, test guard.rs:124); a page still holds no token | guard.rs:17-21 | reasoned |
| a paired device | more than it should | no route gives the agent, endpoint, key or a path; start needs the switch; a yes needs the matching call id | instances.rs:85-121; routes.rs:68-83; kept.rs:66-82 | shown: start_off and stale in stop 31 |
| a stolen `state/` folder | be the server | `server/key.der` and `server/devices.json` are written owner-only (mode 600); `state/state.db`, when used, is made owner-only | serve/identity.rs:35; serve/devices.rs:154-157; store/files.rs:62-65; store/sqlite.rs:34 | reasoned |
| a slow sender | tie up the server | body within 10 s, 64 KB, at most 64 connections | routes.rs:58-61; lib.rs:60 | shown to be **not enough** (below) |

Run for this walkthrough, against the example server on 8931 (the two
scripts are the ones written in the night's review, in
`/private/tmp/claude-501/s/951876630781/scratchpad/review-net/`; `brute2.py`
sends wrong codes on one connection until the answer is not 401; `hold.py`
starts 240 threads that each open TLS, send a pair request promising
60000 bytes and send one, then probes `/v1/hello` for the given seconds):

```sh
echo pair > $S/in.fifo; tail -1 $S/serve.out
python3 -I $R/brute2.py 8931
python3 -I $R/hold.py 8931 20
sleep 2; curl -sk --pinnedpubkey $P -m 15 -w '  [%{http_code}] %{time_total}s\n' $U/v1/hello
```
```text
code T3LFVN
door answered 410 {"error":"Too many wrong codes. On the server, choose Pair a device again.","code":"code_gone"} after 20 tries
probes 3 answered 0 slowest 18.9 s
{"protocol":1,"name":"Studio Mac","paired":false,"may_start":false}  [200] 0.003738s
```

So: the door holds. But one program on this machine holding 240 slow
requests kept every honest request out for the whole 20 seconds, and the
server came back at once when it stopped. Someone on the same Wi-Fi can do
the same, and the paired phone's stream is among what is kept out. The
plan lists it ("It needs a limit per address"); nothing limits per
address yet.

Open items, said plainly:

- **The terminal tool is not a box.** A command runs as the person who started the app, with their files. The person reading each command before saying yes is the only guard (part one, stop 12).
- **A yes from a paired phone runs a command on the server's machine.** It is on by default (`Wish.may_answer`, network.rs:54-55, 67). The Mac says so on the server card: "They may answer an instance's questions too: a yes from a device runs the command on this machine." (network.rs:262). The switch is "Answer only here" (network.rs:278), the tool `allow_answering` (tools.rs:1011), the rule `ForClients::refused` (clients.rs:73-83). The switch refuses with its own code, `answer_off` (403), since 2026-12-16 (`Code::AnswerOff`, core remote/mod.rs:179; clients.rs:78-80). Where the Mac shows who said yes: the tool's line in the run, "…; allowed from <name> (<id>)" (shown.rs:215-217), kept in `answered_by` as a `Who` (mod.rs:295).
- **That name is the device's own choice.** The server keeps whatever name the device sent at pairing (`clean_name`), and it is not unique. Since 2026-12-16 who answered is a type, not a string (`Who::Here` or `Who::Device { id, name }`, core instances.rs:75), and the line shows the device's id beside its name, so a device that pairs as `here` shows as "allowed from here (d2)" (test `a_device_named_here_is_kept_as_a_device`, kept.rs:345; shown.rs:522). Ids are never given twice (devices.rs:54 in the server crate; `server/highest-device.txt` in the app, serve/devices.rs:48).
- **A browser page cannot check a fingerprint.** JavaScript never sees the certificate. The browser as a client is not built (`CANNOT_CONNECT`, host.rs:35-37).
- **Secrets are files with owner-only permission, not the keychain.** The server's key and device list are written mode 600 (above). The **client's** token, `state/client/server.json`, is written owner-only too since 2026-12-16 (`write_private`, connect/mod.rs:314; `-rw-------`, stop 32). In the database store everything is in `state.db`, which is owner-only.
- **The stale-answer check is under the lock.** Until 2026-12-16 `Kept::allowed` checked the call id before `steer` took `ONE_WRITER`, so a yes for an old call could, in a narrow window, answer a newer one. Now `Steer::Allow` carries the call id and `allowed` checks and writes under the one lock (mod.rs:286-298). Test with two threads: `a_yes_for_an_old_question_never_lands_on_a_newer_one` (mod.rs:869).
- **The flood, in numbers (left as built).** 240 slow senders for 20 s: 0 of 3 honest probes answered, the slowest waited 18.9 s; once they stopped, `hello` answered 200 in 0.0037 s. Nothing limits per address; it stays an open item (section 15).

---

## 15. What is not built or not proven, part two

Started from the plan's "Where it stands" (`docs/superpowers/plans/2026-12-15-agent-instances.md:257-308`), each checked.

| item | as found |
|---|---|
| The desktop window looked at by eye | still not. The paths of stops 23-27 were run through `--call` and tests; `keep_going` and `came_back` with a real window were not run for this walkthrough. |
| One test from a client's message to the model's reply coming back to the client | none; section 11 says which tests cover which hops. |
| A real phone | not tried: the local-network prompt, real Wi-Fi through the Mac's firewall, coming back after iOS pauses the app, signing (`crates/app/ios/README.md`). |
| A Connect press on the phone that showed the server only after a relaunch | fixed 2026-12-16 with the window-thread fix (stop 34): on the simulator a pasted link shows "Connecting…" and then the server, with no relaunch (`/private/tmp/claude-501/s/951876630781/scratchpad/fix/shots/3-connecting.png`, `2-connected.png`). |
| The sealed file's work per reload | left as built. Each reload asks the sealed file about every instance about three times (list, open, jobs; question 13). Measured 2026-12-16 (release, `one_step_through_the_carried_file_takes_this_long`, sealed.rs:159): opening the carried file 1.6 ms; one ask on a 30-turn run of 4.7 KB 2.9 ms (directly: 0.03 ms); on a run of 1 MB 11.5 ms (directly: 0.1 ms). So about 9 ms per small instance per reload, about 35 ms per instance that carries a 1 MB tool reply. Nothing caches it. |
| The browser as a client | not built (`CANNOT_CONNECT`, host.rs:35-37). |
| The browser tests | exist (`cargo test-browser`), not run for this walkthrough. |
| Two browser tabs | each runs every instance; no lock (web/running.rs:19-22). |
| A step budget in a page | none (sealed_in_page.rs:27-31). |
| Streaming the model's words, shortening a long run, cancelling a model call | built 2026-12-16; see the last section. |
| Instances on the phone | not built (`CANNOT_RUN_HERE`). |
| A limit per address on the server | not built; the flood above shows why it is needed. |
| The pairing card after 5 wrong codes | fixed 2026-12-16: the server tells its `Owner` when the door's code changes (routes.rs:200-202), and `ForClients` wakes the window (clients.rs:145-148). Test: `the_owner_is_told_when_wrong_codes_change_the_door` (routes.rs:421), `the_server_reads_the_start_switch_from_the_wish_and_a_changed_code_wakes_the_window` (clients.rs:180). |
| A change of the port or name while the server listens | fixed 2026-12-16: restarts (`Stop`, `Start`, and `OpenCode` again if pairing was open; serve/mod.rs:103-115). Test: `a_new_port_or_name_while_listening_starts_the_server_again` (serve/mod.rs:312). No tool changes them yet. |
| The client's token kept owner-only | done 2026-12-16 (section 14). |
| The keychain | not used; files with mode 600 instead (serve/identity.rs:13 says it is later work). |

---

## 16. Questions the owner should ask of part two

Numbered after part one's.

13. **Why does every page read run the sealed file so many times?**
    `state::load_from` lists the instances (`Kept::list` → `shown` → `sealed::want` per instance), then opens each again (state.rs:279-288, another `want`), then reads them all for the jobs (`jobs` → `want` again, mod.rs:458). Each `want` is a fresh interpreter (sealed.rs:61-67). Measured (section 15): about 3 ms per ask on a small run, 11.5 ms on a 1 MB run, so about 9 ms per small instance per reload. It grows with the number of instances times three, at every reload and every event-stream change. Nothing caches it; left as built on 2026-12-16.

14. **Why were there two start switches?** There were: the server crate's own flag and `Wish.may_start`, copied by a `Move::AllowStart` at each reload. Since 2026-12-16 there is one: the server keeps no flag and asks its `Owner` (shared.rs:33) every time; `ForClients` answers from the wish (clients.rs:141). The `hello`, the stream and the start route all read the same answer.

15. **Is `--call` a client too?** No. `tools::call` (tools.rs:57) always steers what is kept in the folder; only the window steers a far server (stop 32). Since 2026-12-16 `--call` says so after an instance tool while paired: "(This acted on this machine's own instances, not on the server this app is paired with.)" (`acted_here`, connect/mod.rs:297).

16. **What happens when two windows share one state folder?** The second runs no job (running.rs:137) but can still write: its presses and the first window's jobs do not share `ONE_WRITER`, which is per program. Two writes at the same moment on the same instance can lose one. The `Files` store replaces each file whole, so nothing is half-written; the database store waits up to 5 s for the other writer (shelf.rs:12-19).

17. **What does a device's id mean after removal?** Nothing is reused since 2026-12-16: `next_id` (server devices.rs:54) is one more than the highest id **ever given** (`Devices::highest_given`), which the app keeps in `server/highest-device.txt` (serve/devices.rs:48), so it survives a restart. Stop 32's rerun: after `forget d1`, the next device is `d2`. Tests: `a_forgotten_devices_id_is_never_given_again` (server devices.rs:170; app serve/devices.rs:216).

18. **Why was "answering switched off" a `not_now`?** It was; since 2026-12-16 it has its own code, `answer_off` (403), beside `start_off` (core remote/mod.rs:179, added within protocol 1). An older client that does not know a code reads it by its status (`by_status`, client actions.rs:90; test `a_code_this_version_does_not_know_is_read_by_its_status`, actions.rs:149).

19. **Is a stopped command really stopped when the app quits?** On quit, every busy job's flag is set and the app waits `QUIT_GRACE`, 150 ms (running.rs:80, 112-123). The terminal tool polls its flag every 20 ms, and a model call's transport every 50 ms; one that takes longer than that to notice is left to the system.

20. **What does the phone show about where a command runs?** The question's title says "May it run <tool> on <server name>?" and the button "Yes, run it there". Since 2026-12-16 the panel agrees: for a far instance it says "Works in the folder <the server's folder>, on <name>. … done by <name>'s app on that machine, commands only after a yes." (`folder_line`, shown.rs:315; `sealed`, shown.rs:336). Simulator: `/private/tmp/claude-501/s/951876630781/scratchpad/fix/shots/4-panel-far-machine.png`.

21. **If I fix `models/local.md`, do old instances use the new address?** No: the endpoint is copied into the instance's `agent` when it is made (`made`, mod.rs:492-495). Only one that never had an agent picks up the file, at Try again (mod.rs:336-339). There is no tool to re-make an instance's agent.

22. **Why did the folder line of a far instance show a path that is not the server's?** It built `folders/<id>` from the id here. Since 2026-12-16 it uses the summary's own `folder` for a far instance (shown.rs:315; test `a_far_servers_panel_names_that_machine_and_its_folder`, shown.rs:589).

23. **Is the wake loop free?** Each `reload_when_woken` keeps one background thread blocked in `recv` for as long as the server or connection lives (wake.rs:34, 52). Two at most today (server, client). The comment says so in effect; it is not a leak, but each new channel added this way costs a thread.

24. **Why did the window freeze when I pressed Connect?** Stop 34: the old list named tools no page calls; the forms send `save_data`. Fixed 2026-12-16 by one classifier over both (press.rs:31); the card says "Connecting…" and the window stays live.

25. **Does pairing by link check the check words?** No: the link carries the pin, and the pin is checked during the handshake (pairing.rs:112-122), so there are no words to compare. Pairing by address is the one that shows them (`Looked::check`, pairing.rs:85), and the type `Confirmed` makes the person's "they match" a step the code cannot skip (pairing.rs:144).

26. **What if the server's key changes?** Every paired client refuses it with `KEY_DIFFERS` (connect.rs:62) and must pair again. The key is made once and kept (serve/identity.rs:26-38); a new certificate for a new address keeps the same key, so the pin stays.

---

## Added on 2026-12-16, in the day

The line numbers of the stops above were set again against the code at the
end of 2026-12-16, after the day's changes below. A later change moves them
again: where one is off, look for the name. What was added in the day, in
the order to read it:

| what | open | the question to ask |
|---|---|---|
| the answer as it is written | `wire/pieces.rs`, then `whole` in each wire | how is an answer in pieces made one body, so `answer` stays one function? |
| cutting a model call off | `agent/src/transport.rs` | which thread reads, and which one watches the flag? |
| the window keeps up | `instances/growing.rs`, then `follow.rs` | why is a growing answer never in the run? |
| the same on a phone | `growing` in `server/src/events.rs`, `remote/mirror.rs` | why does it not grow `version`? |
| shortening a long run | `engine/shorten.rs`, `Turn::Notes` in `run.rs`, `engines/parts/` | what can notes never lose? (`not_replied_to`) |
| what an instance changed | `engine/remembering.rs`, `instances/before.rs`, `core/src/diff.rs` | why is the original kept before the write? |
| a folder of yours | `instances/folders.rs`, `without` and `in_git` in `agent/src/disk.rs` | what is closed to the file tools there? |
| notices outside the window | `alerts.rs` | why does a notice never show the command? |
