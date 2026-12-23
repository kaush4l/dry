// Your picture of the backend: what you described, written down by Claude in the same shape as built.js
// and life.js, so the page can lay the two side by side and mark every difference.
// Each entry says who it is from: `by: "you"` with `said` (your words), or `by: "claude"`: a proposal
// that fills a gap your words left open, shown as one until you confirm or correct it. `open`: not decided.
window.IMAGINED = {
  // { name, kind: "interface" | "abstract" | "implementation", implements: [], extends: null, holds: [{ name, type, many }], said }
  types: [
    { name: "Engine", kind: "abstract", said: "Correctly, engine is the abstract class, but it has 3 methods: initialize, loop, and an exit hook, or more like a save." },
  ],
  objects: [],
  life: [],

  // The engine, the first element we model: everything about it, in one place.
  engine: {
    name: "Engine",
    kind: "abstract",
    said: [
      "Correctly, engine is the abstract class, but it has 3 methods: initialize, loop, and an exit hook, or more like a save.",
      "When we are using the new engine in the brackets or during the initialization is where we also send in the variables in the brackets, and from the application I would expect this to be a compile time check because the objects are initialized based on this skeleton.",
      "Internally, what the engine holds is the prompt template, the list of tools, and any other internal objects that we might want to place in here, and we will think of it.",
      "Response is also actually a part of a prompt template … this will form the instruction set which will be appended to the last of the prompt template, and the model is expected to answer in a format which is parsed back into this object.",
      "The loop is also, from what I understand, while true loop, but as a functional programming, it would mean an event driven. Whenever there is an input, we need a way to invoke it. Something like a multi-threaded queue.",
      "If we have multiple engines and no engine is hard-coded, … every engine has a constant listener from the loop, and these listeners can be configurable, making it easy for me to post a message there.",
      "I think save can be removed as an engine object step because it will be done else.",
      "The server has no concept of long running objects. As soon as it gets a request, it computes the data, writes the output to a DB, and waits for the next request. And at every request, the objects are constructed.",
      "We have the parser readers that read from human readable elements into the object … the engine gets its elements from different sources as each file contributes uniquely. It has two separate locations. One is the system instructions, and the other is the history, which is the messages.",
      "The application builds the UI, which is a blank UI, or from the state that we previously saved. And an engine is nothing but a thread or a new chat template.",
      "Every time the LLM call is being made or the response comes, we store them in another location of agent specific history. … What if the service or the process is a very long running process … the user interrupting in between when he wants to steer the application.",
      "We write an abstract reader so that we can read or write the read implementation methods depending on how we see fit. For example, the reader method can read MD files or even a SQLite database in order to get the prompt template elements.",
      "Now coming to engine, we do not need to specifically treat responses separately. Engine is a collection of elements. And elements can have priority. And by making response a 10, it will be last. And we can easily add new elements to the template.",
      "No. Scratch that. The ordering might not be better. What goes to a prompt is to be learned from existing prompt templates and 12 factor agents and elements. Broadly I see system instructions, tools, context, history, and response instructions.",
      "Its not HelperEngine, its a ReactEngine. Every new engine is a new ReactEngine instance. And every engine since is still an md file. So, md reader with metadata and instructions.",
      "Markdown reader, I see can be abstract. That way, the metadata elements can be variables of the domain object. And as reading is abstract, we can even have the sqlite db where the objects are stored in the particular table name.",
      "So, the history or the messages are also stored using engine named folder. But this is separate from the instructions. This unncessary branching is so that we can have the high level instructions skeleton in engine folder and run time messages in another folder.",
      "An inferred way is much easier. So, I will have engine names and we can create the run time history based on the engine name if absent.",
      "Everything so far is core rust object and traits around basic types. And md file everything is either direct basic data type like string, number or pointers to other object types that are also composed into md files. Engine for example has response and we point it to a response type which is its own file.",
      "I think history format is not good. That looks like a wasted one. We can have one line entry per message. It can be jsonl or md file. Each line will contain only the required metadata. like role, and message and other metadata.",
      "Even tool domain object is simple. Its a name, description and a call method. To keep it standard, the macro can run the tool. To support all kinds of tools, the variations I see is static single tools, or group of tools together form an artifact. That way, we can point to a single tools or an instance or artifact which holds multiple. That way even sub tools or nested tools will allow for nesting and simplifying.",
      "I think the generic engine is constructed with objects, and the sample template before calling the llm should look something like: # Instructions, # Tools (formatted and grouped tools with one tool per line with descriptions: toolX(args): description; nestedTools: .toolA(args): description), # Quest (the goal or the quest), # Context (any artifact or additional context), # History (history of actions), # Response Format. This is just the text parts and multimodal is different.",
      "I forgot the skills. Skills come after the tools. # Skills, ## Available skills [ Skill1: description of the skill, Skill2: description ], Open Skills: Skill1 - skill1 content. We read and have the skills and description and a tool to expand and collapse a skill so that model can decide when to use a skill and close some to save context.",
      "And in the context sections, we also send the prompt context length. Since we have the inference model, we can have the tokenizer to add the total prompt length within the prompt.",
      "On the main include a chat page to show the prompt template and rendered template before calling. Design the chat page to show the system prompt, inference, tools and whole template. I want to chat with the model before adding tools. The default tool for every agent will be a reply tool and the react response object with keys think and act. The setting page allows me to start a default chat with a model. Point to the local glimmer for the default. Local glimmer is hosted on omlx.",
      "Not the python version. The topcoat and the gpui version. The cargo build parameter can take in the parameter to use one over the other. That way UI can be compiled using topcoat or gpui such that we can test both. And gpui can compile to wasm to run the whole thing in browser",
      "For the context length we can have defaults But the drop down show have values 32, 64, 128, 256 and 1M. And the when nothing is mentioned, the default always is 64",
      "Now for the first inbuilt tools. The theme change. The state already holds what themes and the theme is a collection of tools like current, list, apply, and apply_specific. Then when the agent calls the list, we send the list of themes and apply should change the theme",
    ],
    // 2026-12-19: priority was proposed, then scratched by you. What goes into a prompt is to be learned first.
    prompt: {
      by: "you",
      said: "No. Scratch that. The ordering might not be better. What goes to a prompt is to be learned from existing prompt templates and 12 factor agents and elements. Broadly I see system instructions, tools, context, history, and response instructions. And am I missing anything here?",
      // Your five.
      parts: [
        { name: "system instructions", by: "you", seen: "12-factor F2 (own your prompts); every template", says: "Who the engine is, its task, its rules." },
        { name: "tools", by: "you", seen: "12-factor F2, F3, F4 (tools are just structured outputs)", says: "Each tool's name, what it does, its input. The model picks the next step from them." },
        { name: "context", by: "you", seen: "12-factor F3 (retrieved documents, RAG), F13 (pre-fetch what it will almost surely need)", says: "What the engine is given to know for this task: files, documents, data fetched before the model is asked." },
        { name: "history", by: "you", seen: "12-factor F3 (past tool calls, results, other history), F9 (errors added so it can correct itself), F7 (a person's answer is an event)", says: "What happened in this thread: what the person said, what the model did, tool results, errors, a person's answers." },
        { name: "response instructions", by: "you", seen: "12-factor F3 (what structured data to output); LocalAgents RESPONSE FORMAT", says: "How to answer: the Response's instructions, in its format." },
      ],
      // Seen in the sources and not in your five.
      missing: [
        { name: "the input that started this run", seen: "12-factor README: the loop starts from a starting event (a message, a cron, a webhook); LocalAgents put the current request last", says: "The newest input, kept apart from the history so it can be placed where the model looks hardest (often last). Or: it is only the newest line of history. Which one?" },
        { name: "memory", seen: "12-factor F3: past messages or events from related but separate histories", says: "What is kept across threads, not from this one: what the person likes, what was learned before. Different from history, which is this thread only." },
        { name: "examples", seen: "Not in 12-factor; in most templates (smolagents' system prompt, Anthropic's prompt guide)", says: "One or two worked answers: a request, the tools called, the reply. Shows the format better than describing it." },
        { name: "state of the task", seen: "12-factor F5 (unify execution state and business state); smolagents planning steps; a to-do list", says: "Where the task stands: the plan, what is done, what is next. Can be read from the history, or kept and written as a part of its own." },
      ],
      // Not new parts: each folds into one of yours.
      folds: [
        "Errors fold into history (F9): added so the model can correct itself, removed once resolved.",
        "A person's answers fold into history (F7: contacting a person is a tool call; the answer is an event).",
        "Retrieved documents and pre-fetched data fold into context (F3, F13).",
        "Time, date and environment fold into context.",
      ],
      sources: "github.com/humanlayer/12-factor-agents: README, factors 2, 3, 9 and appendix 13, read 2026-12-19. LocalAgents core/engine.py render(): instructions, context (time), history, tools, RESPONSE FORMAT, current request.",
    },
    // How one is made: everything it needs goes in the brackets of `new`.
    made: {
      by: "you",
      said: "When we are initializing, we send in the set of tools or any other parameters through the initialization there. … I would expect this to be a compile time check.",
      says: "Initializing is `new`: everything the engine needs is passed in the brackets. Leave one out, or pass the wrong kind, and the code does not compile.",
      args: ["elements", "tools", "inference (or none)"],
    },
    // What it holds, from the brackets.
    holds: [
      { name: "elements", type: "List<Element>", by: "you", said: "Engine is a collection of elements. And elements can have priority.", says: "The prompt's elements; the response is one of them, not held on its own. Their order is not decided. A PromptReader gets them from the template: MarkdownReader from a .md file, SqliteReader from a table. Which reader is the caller's choice." },
      { name: "tools", type: "List<Tool>", by: "you", said: "the list of tools", says: "The tools it may use, as objects. (We come back to tools later.)" },
      { name: "inference", type: "Inference", by: "you", said: "it can have an inference object, or the whole application is expected to have a static inference to use as a fallback.", says: "Its own way of asking the model, when one is passed in. Without one: the application's own, the same for every engine." },
      { name: "…", type: "other internal objects", by: "you", open: true, said: "any other internal objects that we might want to place in here, and we will think of it", says: "To be thought of." },
    ],
    // One request, start to end. Nothing lives between two requests.
    life: [
      { name: "start: the UI from history/{engine}.md, or blank", says: "The terminal shows what was kept: each > line the person's, each answer's say. A new engine: blank. A task that was going on when the script stopped goes on." },
      { name: "you type, any time", says: "Your words are added to history/{engine}.md at once, also while a step runs, and the worker is told to look." },
      { name: "step: read template + history → new Engine → ask once", says: "Made new from the files for this one step. The model sees the history as it is now, so it sees what you just typed." },
      { name: "add the answer to the history", says: "Only this step's answer, added at the end of the file the moment it comes." },
      { name: "done: no → step again · yes → wait", says: "The answer's done field says whether the task goes on. While it goes on, the worker steps again; at most 30 steps, then it waits for you." },
    ],
    // Its methods, in the order of its life. `new` is the initialize.
    methods: [
      { name: "new ReactEngine(…)", by: "you", said: "When we are initializing, we send in the set of tools or any other parameters through the initialization there.", says: "The initialize: takes everything in its brackets and holds it." },
      { name: "loop()", by: "you", open: true, said: "while true loop, but … event driven. Whenever there is an input, we need a way to invoke it. Something like a multi-threaded queue.", says: "Event driven: waits for an input, and each input invokes it. Inputs wait in a queue. What one invocation does inside is not said yet." },
    ],
    // Response: "take it from the previous implementation". The Rust has two things of that name.
    response: {
      said: "A structured response is the contract, which is a concept not introduced yet, but we can take it from the previous implementation.",
      meanings: [
        { name: "how the model may answer", values: "Reply | Call", at: "crates/core/src/engine/phase.rs:67",
          says: "Set per phase. Reply: with words alone (which ends the turn) or with a tool. Call: only with a tool; the model API is told to give nothing else." },
        { name: "how a turn ended", values: "Said(words) | Asks(call)", at: "crates/core/src/engine/turn.rs:54",
          says: "What a turn gives back. Said: the model answered in words; the run waits for the person. Asks: a tool needs the person's yes or no first." },
      ],
    },
    inference: {
      said: "it can have an inference object, or the whole application is expected to have a static inference to use as a fallback.",
      fallback: "App.INFERENCE",
      original: "The Rust has it as an interface, `trait Inference { fn ask(endpoint, request) }`, passed into each turn (crates/core/src/engine/turn.rs:45).",
    },
    // Your earlier project, LocalAgents (github: LocalAgents, last commit 2026-02-19), read 2026-12-17.
    localAgents: {
      at: "github LocalAgents · core/engine.py, core/responses.py, core/inference.py, channels/base.py, app/state.py",
      rows: [
        { topic: "Made with new, everything in the brackets", match: "same",
          theirs: "web_search_agent = ReActAgent(name=…, system_instructions=\"web_search_agent\", tools=[web_search]). Each engine is one object made at import. (Python: checked when run, not compiled.)", where: "agents/sub_agents/web_search_agent.py" },
        { topic: "Abstract engine, one concrete", match: "same",
          theirs: "BaseAgent is abstract: its invoke() must be written. ReActAgent extends it and writes invoke(). Every engine is a ReActAgent with other arguments, not a class of its own.", where: "core/engine.py:99, 316" },
        { topic: "Prompt template", match: "same",
          theirs: "system_instructions is a key: it loads prompts/{key}.md. render() puts the prompt together, in order: instructions, context (time), history, tools, RESPONSE FORMAT, the current request.", where: "core/engine.py:158, 211" },
        { topic: "Tools", match: "same",
          theirs: "tools is a list of functions or of other engines. An engine given as a tool is called with {query}: an orchestrator's tools are its sub-engines.", where: "core/engine.py:142; agents/orchestrator.py" },
        { topic: "Response: instructions last, answer parsed back", match: "same",
          theirs: "response_model=ReActResponse (observation, thinking, plan, action tool|answer, response). Its fields write the RESPONSE FORMAT section (JSON or TOON); the model's text is parsed back into a ReActResponse.", where: "core/responses.py:19, 275" },
        { topic: "Inference: its own, or the app's", match: "close",
          theirs: "model_id, default the env MODEL_ID. At new, get_implementation(model_id) gives the one inference for that model, shared by every engine using it. An engine cannot be handed an inference object, only a model id.", where: "core/engine.py:135; core/inference.py:225" },
        { topic: "loop(): one input, rounds until an answer", match: "close",
          theirs: "invoke(query): up to 8 rounds of render → ask → parse. action=answer: return it. action=tool: run the tools, add the result to history, go round again.", where: "core/engine.py:327" },
        { topic: "Initialize and an exit hook", match: "close",
          theirs: "Not on the engine. RuntimeObject has initialize() (once) and shutdown(): for long-lived things, the channels and speech, not the agents.", where: "core/engine.py:42" },
        { topic: "A listener per engine, a queue", match: "differs",
          theirs: "One queue (asyncio.Queue) and one worker, for the orchestrator alone, which is named in the code. Channels (WebSocket, Telegram) are the listeners: connect, receive, send, broadcast, disconnect. They all post to that one queue.", where: "app/state.py:239; channels/base.py" },
      ],
    },
    // A point in your own picture to settle.
    abstractNote: "Engine is abstract; ReactEngine extends it. Every engine is a new ReactEngine instance, not a class of its own. Each engine is still an .md file, engines/{name}.md: metadata between --- lines (description, tools, response, format, retries, max_steps), then its instructions. The engine is a domain object, EngineSpec: its fields are the metadata keys. Reading is abstract: MarkdownReader reads engines/{name}.md, SqliteReader reads the row of that name from the table named after the class (EngineSpec); both give back the same EngineSpec, which makes the ReactEngine. Its run-time messages are kept apart from its instructions, inferred from its name: engines/ holds the skeleton, history/{engine}.jsonl the messages (made when absent; one line per message: role, words, at), written as they come. A tool is a name, a description and a call, written by a #[tool] macro; an artifact groups tools and other artifacts, so tools nest and are called by path, written as listed: notes.tags.add(home). The prompt is the owner's template of titled sections: # Instructions, # Tools, # Skills, # Quest, # Context, # History, # Response Format (text only; multimodal apart). Skills are listed always and opened or closed by the model (skills.open, skills.close), read back from history. # Context holds the prompt's length by the model's tokenizer. Every engine has reply and the React response (think, act) by default. lanes/engine-py/main.py serves a chat page on :8160; settings start a default chat with glimmer on oMLX (127.0.0.1:8873). Spec: docs/superpowers/specs/2026-12-19-engine-response-spec.md; Python replica of the Rust crate: lanes/engine-py. Each request makes a new ReactEngine, which reads its thread's messages back. Prototype: lanes/model/prototype/engine_prototype.py.",
    readerAbstractSaid: "Markdown reader, I see can be abstract. That way, the metadata elements can be variables of the domain object. And as reading is abstract, we can even have the sqlite db where the objects are stored in the particular table name.",
    readerSaid: "Its not HelperEngine, its a ReactEngine. Every new engine is a new ReactEngine instance. And every engine since is still an md file. So, md reader with metadata and instructions.",
    replaced: [
      "Response is no longer held on its own or passed separately to new: it is one of the elements.",
      "Priority (1 to 10, response at 10) was proposed and scratched: what goes into a prompt, and in what order, is to be learned from existing templates first.",
      "save() is gone from the engine: saving is done elsewhere.",
      "◇ my proposal for the long task: the unit is one step (one model call), not one task. The worker steps while the last answer says done: no. What you type is added to the history between steps, so the next step sees it. Seen working: the counter was told mid-way to count backwards from 20, and did, one step late.",
      "No long-running engine: each request reads the instructions and the history, makes a new Engine, runs its loop once, writes the history back, and lets the engine go. History is a human-readable file, read with parse and written with to_string.",
      "Built: lanes/engine-rs/src/main.rs, a plain Rust script. While true: read a line, engine.run_loop(line), print the answer. Its prompt comes from prompts/chat.md, or from prompts.db with --db.",
      "Before, I drew each part picked by a key at initialize(), at runtime. Now: everything comes in the brackets of new, checked when the code compiles.",
    ],
    code: {
      at: "java/src/main/java/dry/lane/domain/Engine.java · engine/Agent.java · model/ModelClient.java",
      same: [
        "Inference: an interface (ModelApi) with four implementations, and one for the whole lane, which is your fallback.",
        "Response, as how the model may answer: each phase has it (Phase.response: reply | call).",
      ],
      says: [
        "Engine is a record holding an engine file's text, made by reading a Markdown file at start, not with new by the code. Nothing is checked when compiling: a mistake in a file is found when the lane starts.",
        "There is no prompt template object: the class Prompts puts the prompt together from the engine's text.",
        "Tools are names (strings), not objects; one class, Tools, runs them all.",
        "An engine cannot have its own inference: every engine uses the lane's one.",
        "There is no loop() or save() on the engine: the host's worker goes round, and saves after every change.",
      ],
    },
  },

  // The structured response, the second object modelled (2026-12-19). One of the engine's supporting objects.
  response: {
    said: [
      "Most of the front-end UI is component based, a component and how it behaves is the code, but what to put in the component and what to show is coming from the data. The behavior is still code, like what to do when it clicks, what to point it to.",
      "I think this is the similar pattern for the backend as well. We do have components, more like domain objects, which have a clear defined behavior that don't deviate.",
      "The backend objects I currently see as only an engine object at the high level. The other objects do support, but they do have clear life cycles.",
      "Structured response, which is converting the object into appropriate instructions for the LLM.",
      "A structured response is the contract … we also pass the new of response object with the appropriate variables.",
      "This will form the instruction set which will be appended to the last of the prompt template, and the model is expected to answer in a format which is parsed back into this object.",
      "I define the domain object and lifecycle and the inputs to initialize the objects still do come from an MD file so that the lifecycle and object acts as a skeleton and the data still comes from the MD file.",
      "The supported format is not just json. It will be toon as well. So, the same object can be written as instruction in both JSON and toon. And parse get json or toon based on that. So we need to support similar format read to parse it back into the object.",
      "With last experience, I learned having one line might break things. So the goal is to have key with [] an array to parse all its values as a list to allow for single or multiple values as default and easy standard.",
      "What I would define would be the md file of key and description and file name will be the object name.",
      "What happens when anything fails is flow. The flow is decided in the engine. The response is a helper style function.",
      "In testing, I used think, act, response. And I realized response was being repeated. So, rather I added a tool called reply and when engine gets this, we can stop the loop.",
    ],

    // Decided 2026-12-19: failure is flow, and flow belongs to the engine.
    flow: {
      by: "you",
      said: "What happens when anything fails is flow. The flow is decided in the engine. The response is a helper style function. The flow is if the parsing fails, we send it back to the model to retry. And if it fails again, we stop. So how many times to retry depends on engine and may be configurable. The current one is good.",
      says: "Response only writes instructions and parses; when parse fails it returns the error and does nothing else. The engine decides: send the error back to the model and ask again; if that fails too, stop. How many retries is the engine's, and can be set; one retry is the default.",
    },

    // Decided 2026-12-19: no say/response field; a reply tool answers the person and ends the loop.
    reply: {
      by: "you",
      said: "In testing, I used think, act, response. And I realized response was being repeated. So, rather I added a tool called reply and when engine gets this, we can stop the loop.",
      says: "The fields are think and act. Answering the person is a tool, reply, called in act like any other tool. When the engine sees reply, it gives its words to the person and stops the loop. No done field: reply is the stop.",
    },

    // Decided 2026-12-19: every key is a list; the .md is only keys and descriptions; its file name is the object's name.
    lists: {
      by: "you",
      form: "think []\nact []",
      said: "Key with [] an array to parse all its values as a list to allow for single or multiple values as default and easy standard. The format is 'thinking: [] say: [] done: []'. And yes, use quotes. And I think we can remove the ':'",
      says: "Every field holds a list of values: one value is a list of one. In TOON each key is on a line of its own, written key [] with no colon, its values inside the brackets, separated by commas. A value that holds a comma is written in quotes, and parse keeps quoted text whole. In JSON each key holds an array.",
    },
    file: {
      by: "you",
      said: "What I would define would be the md file of key and description and file name will be the object name.",
      says: "responses/Standard.md makes the object Standard. The file holds only its keys, each with its description, in order. Nothing else is written in it.",
    },

    // Decided 2026-12-19: one object, two formats. The format is an interface with two implementations.
    formats: {
      by: "you",
      said: "The same object can be written as instruction in both JSON and toon. And parse get json or toon based on that.",
      says: "The Response (its fields) does not change with the format. A Format turns the fields into instructions and reads an answer back into the same object. Json and Toon are its two implementations; which one is used is chosen per response.",
      // Your archived dry-learn-arch already had this shape.
      before: {
        at: "dry-archive/dry-learn-arch/crates/core/src/response.rs · responses.md",
        rows: [
          "trait ResponseFormat { name, instructions(contract), parse(contract, text), write(answer) }: one interface, two implementations, Json and Toon { separator }.",
          "responses.md: a `format: toon` line, then a table of key | description. The contract and the format are kept apart, so an engine can switch format without touching its fields.",
          "Toon writes one `key: value` line per field, in order; a long value goes on over the next lines. The separator can be changed (`toon=` writes `key= value`).",
          "Toon's parse forgives two slips: prose before the first key becomes the first field, and a key glued to the end of another line opens its field there.",
          "If a TOON answer has no key lines, it is read as JSON instead, so an answer in the other format still reads.",
          "Both drop a ``` fence the model puts around the answer.",
          "write(answer) turns an answer back into its text, for the history. A test checks every format reads back what it writes.",
        ],
      },
    },

    // The same split, front and back: what is code, what is data.
    split: [
      { side: "UI component (skeleton)", code: "how a card draws; what a press does (a named Rust function)", data: "what the card shows: its words, its records, which function the press points to (pages/*.md)" },
      { side: "Structured response", code: "how fields become instructions; how an answer is found and parsed back", data: "which fields an answer has, and what each is for (from an .md file)" },
    ],

    // One round trip, as engine-rs does it today (built: read from the code).
    trip: [
      { name: "Response", kind: "object", at: "engine-rs/src/main.rs:85", says: "Made with new, given its fields: each a name and what it is for. Today the fields are written in the code, in Response::standard() (main.rs:112)." },
      { name: "instructions()", kind: "code", at: "main.rs:121", says: "Writes the fields as a '## Response format' section: answer with one JSON object and nothing else, then one line per field." },
      { name: "last in the system prompt", kind: "code", at: "main.rs:341", says: "system_prompt(): the template's instructions, then ## Tools, then the response format, last." },
      { name: "the model answers", kind: "data", at: "main.rs:360", says: "inference.ask(messages) gives back words. A model may write words around the JSON, or several answers at once." },
      { name: "parse(words)", kind: "code", at: "main.rs:142", says: "Finds the first JSON object (first_object, main.rs:131), then reads each field of the contract in order. A missing field is an error." },
      { name: "Answer", kind: "object", at: "main.rs:91", says: "Each field and its value, in the contract's order. answer.get(\"say\") is what the person sees; goes_on() is done == \"no\"." },
    ],
    failed: "When parse fails, the step stops with the error (main.rs:361 returns Err; the worker prints it and stops, main.rs:403). Nothing is asked again.",

    // The life of one Response: built, from the code.
    life: [
      { name: "new, with the engine", says: "Made for each step, passed into new Engine(…) (main.rs:370). Holds only its fields; never changes." },
      { name: "instructions(), once", says: "When the prompt is put together, before the model is asked." },
      { name: "parse(words), once", says: "When the answer comes back. Also used to read old answers in the history (main.rs:223, 443)." },
      { name: "gone, with the engine", says: "The engine is used up after one step; the Response goes with it. Nothing is kept but the answer's JSON in the history." },
    ],

    // Four ways the same round trip is done, side by side.
    compare: {
      columns: ["LangChain: prompt + parser", "LangChain: with_structured_output", "LocalAgents: ReActResponse", "engine-rs today"],
      rows: [
        { q: "Where the fields come from", a: [
          "A Pydantic class: each field and its Field(description=…) becomes a JSON schema property.",
          "The same Pydantic class, a TypedDict, or a JSON schema written by hand.",
          "The Python class ReActResponse: observation, thinking, plan, action (tool | answer), response.",
          "A list of (name, what it is for) written in Response::standard().",
        ] },
        { q: "What the instructions say", a: [
          "get_format_instructions(): answer with a JSON instance of the schema below; one good and one bad example; then the whole JSON schema (its top title and type removed).",
          "No text instructions: the schema goes to the model's API, as a tool the model must call, or as the API's own JSON-schema mode.",
          "The fields write a RESPONSE FORMAT section, as JSON or as TOON.",
          "'## Response format': one JSON object and nothing else, then one line per field: name and what it is for.",
        ] },
        { q: "Where they go", a: [
          "Wherever the prompt template puts {format_instructions}, filled in with .partial().",
          "Outside the prompt: in the API request.",
          "render(), in order: instructions, context, history, tools, RESPONSE FORMAT, then the current request.",
          "Last in the system prompt, after the tools.",
        ] },
        { q: "How the answer is read back", a: [
          "parse(): strips code fences, reads the JSON, then the Pydantic class checks every field and type.",
          "The tool call's arguments become the class (PydanticToolsParser). include_raw=True also gives the raw answer and any error.",
          "The model's text is parsed back into a ReActResponse.",
          "The first JSON object in the words; each field read in order, as text.",
        ] },
        { q: "When it fails", a: [
          "OutputParserException, holding the model's words. Optional repair: OutputFixingParser sends the bad words, the instructions and the error back to the model; RetryWithErrorOutputParser sends the original prompt too.",
          "The API itself keeps the answer to the schema (strict modes); a refusal or bad answer shows as parsing_error.",
          "—",
          "The step stops with the error. No second try.",
        ] },
        { q: "Checked when compiled?", a: [
          "No: Python. Checked when the answer is parsed.",
          "No: Python.",
          "No: Python.",
          "Half: Response and Answer are types, but a field is looked up by its name as text (answer.get(\"say\")): a typo compiles.",
        ] },
      ],
    },

    // My proposal: the Response as a backend component, data from .md, code fixed. Not decided.
    proposal: {
      by: "claude",
      file: "responses/Standard.md",
      md: [
        "- think: one short sentence on what you do in this answer",
        "- act: the tools to call, in order; call reply to answer the person and end the task",
      ],
      says: "responses/Standard.md holds the data: only its keys, each with its description. Its file name is the object's name. The build reads it (as skeleton's build reads pages) and writes struct Standard, every field a list, so answer.say is a field the compiler knows and a typo in a field name is a build error. The behaviour is written once: Format (Json, Toon) turns the keys into instructions and reads words back into lists. ◇ Which format a response is written in is then not in its file: my proposal is that whoever makes it says, as new(…) does for everything else.",
      rust: [
        "// Written by the build from responses/Standard.md. Not by hand.",
        "pub struct Standard {",
        "    pub think: Vec<String>,      // one short sentence on what you do in this answer",
        "    pub act: Vec<String>,        // the tools to call, in order; reply ends the task",
        "}",
        "",
        "// Written once, by hand: how fields are written and read back.",
        "pub trait Format {",
        "    fn instructions(&self, fields: &[Field]) -> String;",
        "    fn parse(&self, fields: &[Field], words: &str) -> Result<Values, ParseError>;",
        "    fn write(&self, values: &Values) -> String;   // back to text, for the history",
        "}",
        "pub struct Json;                                  // impl Format for Json",
        "pub struct Toon { separator: &'static str }       // impl Format for Toon",
        "",
        "// Written once, by hand: what every response does, in any format.",
        "pub trait Response: Sized {",
        "    const FIELDS: &'static [Field];               // key and description, from the .md file",
        "    fn instructions(format: &dyn Format) -> String { format.instructions(Self::FIELDS) }",
        "    // Gives back the error and nothing more: whether to ask again is the engine's flow.",
        "    fn parse(format: &dyn Format, words: &str) -> Result<Self, ParseError> {",
        "        Self::from_values(format.parse(Self::FIELDS, words)?)",
        "    }",
        "    fn from_values(values: Values) -> Result<Self, ParseError>;   // written by the build",
        "}",
      ],
    },

    // Not decided: each changes what gets built.
    open: [
      { name: "Instructions in the prompt, or the API's own structured output", says: "Text instructions work with every model, local ones too. The API's JSON-schema mode keeps the model to the schema but only some APIs have it." },
      { name: "Fields from .md at build, or at run time", says: "At build: typed, checked, but a new response needs a rebuild. At run time: editable live, but fields are looked up by name, as today." },
      { name: "An answer in the other format", says: "The model was told TOON but answered in JSON. Your archive read it anyway (TOON first, then JSON). Keep that, or refuse it as a wrong answer?" },
      { name: "How a tool call is written in act", says: "A value in act is one tool call. ◇ My pick: the tool's name, then its input, as reply \"16\" or read \"notes.md\"; quotes as for any value. What goes back to the model when a tool fails is the engine's flow, like a failed parse." },
      { name: "What goes back on a retry", says: "◇ My pick: the parse error and the model's own words, then the same instructions again (LangChain's RetryWithError does this). Only the error would cost less but the model may not see what it wrote." },
      { name: "Where the format is chosen", says: "The .md now holds only keys and descriptions, so `format: toon` is not in it. ◇ My pick: whoever makes the engine passes the format in new(…), like its tools and inference; the same Standard can then be asked as JSON by one engine and TOON by another." },
      { name: "Values other than text", says: "Every value is a list of text for now; a tool call in act is text too, read by the engine. Later a key could say its kind (a number, a tool call). Not now?" },
    ],
  },
};
