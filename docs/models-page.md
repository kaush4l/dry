# The Models page

2026-12-24, the person's words: *The models are not easy to add and navigate. I want to make it an easy experience.
There are 3 different entries, and different places and not clear.* And: *We just support the basic OpenAI, Anthropic
and command line tools, and we can have suggestion presets to show the arguments for command line things, specifically
the FM, and use FM to be the baseline of an agent.*

This was the design. **It is built.** Where what was built differs from
the drawings, section 14 says so, with what was settled of the 23 findings of those who read the design. What was measured
says so; what was not is in section 13.

**In short.** One page, Models, in the main menu. It says who thinks, hears and speaks, lists your models, and has one
button, "Add a model". A chip with the model's name on Chat and Super agent swaps it in two presses. A model is one file, `models/{name}.md`, whatever it is.

## 1. Today: every place, and what you must know there

| Place | What it does | What a new person has to know |
|---|---|---|
| Chat, first screen: "Connect a model" | looks at five ports, or takes an address and a key | that a server must run; that "More" hides the key |
| Chat, "Model and server" | the same card, the answer's settings, and "What the model is sent" | that a model's settings are in the chat's bar |
| Settings, "Hearing, speaking and thinking" | picks who listens, speaks, thinks; settings from the model's data | that "the chat's model" is one of the rows and is set elsewhere |
| Settings, then Models | three forms: by address, written out, by a command; the kept list | what an API is; what "holds" is; that the key here is the NAME of an environment variable, not the key |
| Settings, right column | two cards, "The chat's model" and "Models" | which of the two is meant |
| Super agent, with none | "Connect one on the Chat page" | that Chat owns the model |
| Home, with none | the same warning twice, sending you to Settings, then Models | that this is another place than Chat, with another list |
| Home, an instance: model choice | names of files, and the chat's model if its server wants no key | why the chat's model is sometimes not there |
| Agents: an agent's model | the raw names of the chat's server, and the other files' names | that these are two kinds of name in one list |
| Dashboard, model tiles | shows them, leads to Settings, Models | nothing |
| The agent's tools | `change_model`, `save_model`, `look_at_models`, `keep_model`, `add_command_model`, `set_voice` | nothing; but six ways to one thing |

Behind it are **two stores**: the chat's `settings.md` in the chat's own store, and `models/*.md` in the app's. That is
why there are two adding places, two lists and two kinds of key.

What goes wrong with it:

- A model added in Settings is not in use. It has to be pointed to in a third place.
- A program can be added, but cannot think in the chat.
- A server that wants a key works in the chat and not in an instance, and the other way round, for no visible reason.
- When the browser forbids the whole local network, the message names port 11434. Five tries failed the same way, and
  the app shows the first by the order of the address as text; "11434" sorts first. Nothing was wrong with that port.

## 2. The one way

1. **One page**, `ui/pages/models.md`, in the menu after Agents. Every other place names the model in use and leads
   here, or opens the same adding in place. No other place has its own form.
2. **One store**, `models/{name}.md`. The chat's connected model is one of them.
3. **One model for the whole app** for each of thinking, hearing and speaking. An agent may be set to its own; that
   stays on the Agents page and in the chip.
4. **Three kinds and no more**: a server of the OpenAI kind, a server of the Anthropic kind, a program on this
   computer. No word or preset for a certain server.
5. **Added is in use** if nothing was. If something was, the new one is in the list and one press uses it.
6. The words API, endpoint and context are not on the page until "More" is opened.

The direction given for this work was kept, with three changes, each because the drawn screen was worse without it:

- "Add a model" is at the **top of the page**, beside its title, and the adding opens there. Under "Your models" it was
  below the fold at 375.
- What was found and is already yours is not offered again; it is one quiet line ("Already yours: …").
- The first screen in a browser shows one button and does not look by itself, as looking makes the browser ask the
  person for the local network. The press on "Add a model" is the look: there is no second button to find.

## 3. Presses, before and after

Counted from the screen named, without typing. "Boxes" are fields to fill.

| What you want | Today | New |
|---|---|---|
| First start, one model runs on this computer | 1 | **1** (Add a model; the only one found is used) |
| The same, several run | 3 (Look, open the list, pick) | **2** (Add a model, Use) |
| The same, from Super agent | one more, and another page | the same as from Chat, in place |
| On the internet, with a key, many models | 4 and 2 boxes (More, Find, open the list, pick) | 4 and 2 boxes (Add, Open, Find, Use) |
| On the internet, with a key, one model | 2 and 2 boxes | 3 and 2 boxes: **one more than today** |
| A second model, kept beside the first, and used | Settings, Models, fill, Keep, back, Use: 5 or more, up to 4 boxes | **3** (chip, Add a model, Use) |
| Swap between two you have | Settings, scroll, Use; or five presses through Chat | **2** (chip, pick) |
| Use a program signed in as you | not possible in the chat | **3** (Add, Use, yes to the question) |
| Change who speaks | Settings, scroll, Use | Models, Swap, pick: 3, no scrolling |

The one press more for a key is the price of the key not standing on the first screen for all who have none.

## 4. The screens

Each was also made as an HTML mockup with the default theme's font and colours, rendered with headless Chrome at 1280
and 375, light and dark, and looked at. None is wider than its window. They are mockups, not the app. Names of models
in them are made up or examples.

**Models**

```text
 Models                                                      [ Add a model ]
 Who thinks, hears and speaks for you. One of each for the whole app.

 In use
 ┌──────────────────────────────────────────────────────────────────────┐
 │ Thinks   large-1        ● Answers now. On this computer.    [Swap ⌄] │
 │ Hears    This device    ● Ready. Asks for the microphone    [Swap ⌄] │
 │                           the first time.                            │
 │ Speaks   Kokoro         ● Ready. In this app.               [Swap ⌄] │
 └──────────────────────────────────────────────────────────────────────┘
 Your models
 ┌──────────────────────────────────────────────────────────────────────┐
 │ large-1  thinks                                          In use    ⌄ │
 │ On this computer. Reads about 48,000 words at once.                  │
 │ fm  small  thinks                                        [Use]     ⌄ │
 │ A program that comes with this Mac. Reads about 6,000 words at once. │
 │ large-2  thinks                                  [Type the key]    ⌄ │
 │ ○ Its key is needed again. At models.example.com.                    │
 │ Kokoro  speaks                                           In use    ⌄ │
 └──────────────────────────────────────────────────────────────────────┘
```

A state is never a colour alone: it is a sentence with a dot. "Answers now" is said only after the server answered the
last look or question; before that it is "Not asked yet". The model in use is first in the list. "About 48,000 words" is
three quarters of the tokens, rounded; the exact number is under More. At 375 the role stands above the name.

**Settings of a model, under its row**

```text
 │ large-1  thinks                                          In use    ⌃ │
 │   Reasoning                      ( none | low | medium | high )      │
 │   How long it thinks before it answers                               │
 │   The super agent may use it                                 [Off]   │
 │   Also set for   ada, an agent of yours          Open the agents     │
 │   › More   Longest answer, how much it reads, its address    Remove  │
```

The settings come from the model's own data, as today. A parameter gets one new line, `behind: more`. Remove asks once,
in place, and says who then thinks (or that nobody does) and which agents were set to it. Nothing else is chosen in
silence.

**Add a model**

```text
 Add a model                                                      Close
 ┌──────────────────────────────────────────────────────────────────────┐
 │ Found on this computer                                               │
 │ large-3    Runs on this computer.                              [Use] │
 │ claude     A program signed in as you.                         [Use] │
 │            What you send goes to its maker.                          │
 │ Already yours: large-1, fm                                           │
 │ Another way                                                          │
 │ On the internet, with a key                                   [Open] │
 │ A program on this computer                                    [Open] │
 │ To hear and speak, in this app                                [Open] │
 └──────────────────────────────────────────────────────────────────────┘
```

It looks at once. Rows come as they are found. More than six from one server: the first six and "Find by name". The last
row holds what this app can fetch (78 MB to hear, 344 MB to speak), each with its size before the press; it is drawn
here and not in the mockup. A way the target does not have is not drawn at all.

**On the internet, with a key**

```text
 │ Address   [ https://models.example.com                             ] │
 │ Key       [ ••••••••••••••••                                       ] │
 │ Held until the app is closed, sent to that address only, in no file. │
 │ [ ] Keep it with your passwords                                      │
 │ [Find its models]  Back                                              │
 │ › More                                                               │
```

Which of the two kinds it is, the app finds by asking the same address both ways, with and without `/v1`; under More it
can be set. The key is sent to nothing but the address typed. If the server gives no list, a box "The model's name"
appears there. More also has the longest answer, how much it reads, and "Write its file" for all else.

**Nothing to use, by what was the matter.** One sentence, the first that is true:

| What the look met | What it says |
|---|---|
| a server that wants a key | "A server on this computer wants a key." and the key's box |
| a server that refuses pages | "A server runs here but does not let this page ask it. Allow this page in its settings." |
| a server with no model loaded | "A server runs here with no model. Load one in it, then look again." |
| the browser forbids **all** | "This browser lets the page reach nothing on this computer. Allow the local network in the site settings beside the page's address, then look again." No port is named. |
| a browser that never can | "This browser does not let a page reach this computer." No "look again" |
| nothing there | "No model runs on this computer. Start your model's program and look again, or use one on the internet." |

"Allow the local network" is said only when *every* try was refused that way.

**Chat and Super agent, with none**

```text
 Mac with fm                                     Browser, or a Mac without
 ┌───────────────────────────────────────────┐   ┌────────────────────────────┐
 │ It needs a model to think with.           │   │ It needs a model to think  │
 │ This Mac has one.                         │   │ with, and none is here yet.│
 │ fm  small                        [Use it] │   │ [Add a model]              │
 │ Comes with this Mac. Nothing leaves it.   │   └────────────────────────────┘
 │ Good for short tasks.                     │
 │ [Add another model]                       │
 └───────────────────────────────────────────┘
```

"Add a model" opens the same adding inside that card. Home and an instance have the same card, once. A Mac with no
model opens on Chat, as the browser does.

**The chip**

```text
                              [ large-1 ⌄ ]
                 ┌──────────────────────────────────┐
                 │ Thinks for every agent           │
                 │ ✓ large-1    on this computer    │
                 │   fm small   comes with this Mac │
                 │   large-2    its key is needed   │
                 │ ──────────────────────────────── │
                 │   Add a model                    │
                 │   All models and their settings  │
                 └──────────────────────────────────┘
```

It names who answers *here*. For an agent set to its own model it reads "fm, only ada"; the list is then headed "Only
for ada", changes only that, and has "Use the app's again". An answer being given is ended by the model that began it.
A quest takes the new one at its next turn. If the model in use is gone, the chip says so; no other is taken in silence.

By keyboard: the chip and Swap are buttons that open with Enter or Space, arrows move, Enter picks, Escape closes and
gives the focus back. The adding puts the focus on its first row, and in the first box when a form opens.

**"What the model is sent"** leaves with the "Model and server" screen. The line under the chat's box, "Prompt length:
about 2914 tokens", becomes the button that shows it.

## 5. Programs and presets

A program is a file of the kind model, like a server. A preset is such a file that ships: `models/fm/model.md` and so
on, beside `models/kokoro`. The five calls work on it as on any other. To swap or add a preset is to change data.

```text
## model
name: fm
runs: command
program: fm
arguments: respond --no-stream --greedy --model system
holds: 8192
max_tokens: 2048
check: models
check-says: ✓ system
at-once: 1
about: models.fm-about
leaves: nothing
```

- `arguments` is split as it would be typed, with `"…"` and `'…'` around what has blanks, and given to the program as it
  is. No shell reads it. `""` is an empty argument.
- `picture` is what the program is given besides to be shown a picture, and `picture_says` what is said to it after the
  prompt instead; `{file}` in them is the picture's file. A line typed for one of the four gets that one's own.
- `count` is what the program is given to count tokens, `without` the variables of this app it does not get. Both are part
  of the line that the person says yes to.
- The prompt goes in on the program's input, never as an argument, where other programs could read it. What the program
  writes is the answer.
- `for: steps`, which no preset has, says that it is one for a short, bounded step, and thinks for no agent. It is then offered to nobody as who
  thinks, and refused where it is named as that.
- `check` is asked without a prompt to see that it is ready. **Its exit code is not used**: `fm models` ends with 1 on
  this Mac although `system` is there, since the other model, `pcc`, is not. The line is read by how it begins: the name
  of the model stands after it.
- A parameter may name an argument: `as: --model {value}`. It is one argument, and a value beginning with `-` is
  refused.
- A program runs in a new empty folder, and Stop ends it with all it started. (In a run of an engine it is still started
  through `sh -c` in the app's folder, and Stop ends only the shell.)
- The person's own older `command:` lines keep their meaning, shell and all. A file of theirs named like a preset wins
  over it, and its row says "Yours: runs with its own tools".

**Finding one.** The preset's program is looked for in the PATH, then in the usual folders (a list in data), since an
app opened from the Finder has a short PATH. Not there either: the person's shell is asked once where it looks. The file itself is started, never an alias. That matters: on the Mac used
here an alias of the person's gives one of these programs leave to do everything. Not found: not offered.

**What each preset turns off, and what is left.** Read from each program's `--help` and version; none was given a
prompt.

| | Arguments beyond the plain call | What is left, and said on the page |
|---|---|---|
| `fm` | none needed; it has no tools | Nothing leaves this Mac. Small. |
| `claude` 2.1.356 | `-p --tools "" --strict-mcp-config --safe-mode --no-session-persistence` | Its own tools are off. What your organisation set for it still holds. Counts on your account; what you send goes to its maker. |
| `codex` 0.177.4 | `exec --sandbox read-only --ephemeral --ignore-user-config --ignore-rules --skip-git-repo-check --color never --disable shell_tool … -` | **It can still read files on this computer that you can read**, and send what it read to its maker. It cannot change them. Counts on your account. |
| `copilot` 1.0.129 | `-s --no-ask-user --no-custom-instructions --disable-builtin-mcps --deny-tool=shell --deny-tool=write --disallow-temp-dir --no-auto-update` | It can read the empty folder it runs in. Servers of tools you set up for it stay there, but what would ask you is refused. Counts on your account. |

- **`claude` is held open** for as long as a piece of work goes on (`session:` in its file, 2026-12-25), and has the tools of the
  agent it works for and no other: the engine gives them, runs them, and asks you where it always asks. Your settings, hooks,
  skills and servers for it are left out. What you say is read by it after the call it makes; Stop ends it and all it
  started. Where your plan is used up it waits, says until when, and goes on by itself. An agent's file may name its `model:`, and
  with `may_use:` the models it may pick for others; never one that you did not let it use.
- For `codex`, the program's own list of features was asked with ten of them disabled: nine went off, `unified_exec`
  stayed **on**. So the page may not say its tools are off. The sandbox is what holds it. An unknown feature name is an
  error there, so a new version may refuse the preset; the row then says "This version was not understood" and leads to
  More.
- `COPILOT_ALLOW_ALL` in the person's environment would allow everything. It is taken out for the call.
- `claude --bare` would turn off more, but also the login by account; it is not used.

Using a program asks **one question first**, whoever wrote its file, as it costs the person's account and sends their words out:

```text
 │ Use claude?                                                          │
 │ It is signed in as you: each answer counts on your account with it,  │
 │ and what you send goes to its maker. Its own tools are turned off.   │
 │ What your organisation set for it still holds.                       │
 │ [Use claude]  Not now                                                │
```

The app agrees to the licence of `fm` for nobody.

"A program on this computer" is for any other: a name, and the line as you would type it. Before it is kept, the page
says it runs with whatever that program may do.

Only these four names stand on the page. No other brand does.

## 6. The small window

`fm`'s model on this Mac holds **8,192 tokens in all**, the prompt and the answer together. That is measured, and it is
not the 32K first thought of; `pcc`, the larger one, says it is only for the Terminal app and could not be measured. A
short call took 0.3 to 1.4 seconds, one of 7,110 tokens 8.7 seconds.

| Part of 8,192 | Tokens |
|---|---|
| the prompt: instructions, open skills, goal, last actions | at most 6,000 |
| of which the chat's fixed part today | about 2,900 |
| the answer or action | at most 2,000 |
| spare, since a count is an estimate | about 190 |

What the models page and its files owe to that:

- The file's `holds: 8192` is the length the app keeps to. 8K becomes a length the chat knows; today the least is 32K.
- `max_tokens` is 2,048 in the file. Of what a model holds a prompt has 73 percent at most and an answer 24, never more
  than `max_tokens` ([context.md](context.md)).
- The page says "small" and "Good for short tasks", and does not promise more. The chat shows "about 2914 of 8192".
- Swapping a small model into a long chat loses nothing: the kept chat stays whole, and what is *sent* is shortened.
  With the larger model back, more is sent again.
- `at-once: 1`, until more than one at a time is measured.
- The windows of the other three programs are not known. The app does not make one up: the ordinary default holds, and
  More says it was not told.

How the prompt is kept that short (skills opened and closed, a list of the last five actions, the length told to the
model, curated work for sub agents) is in [context.md](context.md) and [super-agent.md](super-agent.md). The page only
gives it the two numbers.

## 7. What each target can and cannot do

| | Mac | Browser | iPhone | Linux, Windows |
|---|---|---|---|---|
| Look on this computer | yes | yes, if the browser and the server allow it; never in Safari on an https page | no | yes |
| With a key, on the internet | yes | yes, if that server lets pages ask it | yes | yes |
| Keep the key | password store, if you tick it | no: gone when the page is reloaded | to be tried | to be tried |
| A program | yes | no | no | yes, if one is there |
| `fm`, for one short step | known, and used by nothing yet | no | no | no |
| Hear and speak in this app | yes | no | the device's own | no microphone or loudspeaker yet |

The page draws only what the target can. One closed line at the end, "Not here", gives the reasons in a sentence each,
so nobody looks for a button that another computer has.

An instance on another computer uses that computer's models and keys. A key typed into the app is **not** given to an
instance, as today; its row there says "Its key is with the app only", and names the environment variable as the way.

## 8. What is kept, and how it is carried over

**The chat's model.** `settings.md` becomes `models/chat.md`. The name stays `chat`, so all that already names it goes
on working: the pointer `models.think`, agents set to it, instances, the settings kept as `chat_…`.

| In `settings.md` | Goes to |
|---|---|
| `api`, `base`, `model`, `max_tokens` | `api`, `address`, `model`, `max_tokens` in `models/chat.md` |
| `sees_pictures`, `makes_pictures` | `sees: pictures`, `makes: pictures` |
| `needs_key` | `key: asked`: the person types it. Never the key |
| `temperature`, `reasoning`, `context` | the settings `chat_temperature`, `chat_reasoning`, `chat_context` |

- The old file has defaults of its own for a missing line (reasoning "low", temperature "0.2", longest answer 16,384),
  and the new ones differ (8,192). What was *in force* is written out, so nothing changes under the person.
- `max_tokens` goes to the file and not to a setting: a value outside the setting's range would be replaced by the
  default, without a word.
- `models.think` is written: `chat` if a server was connected; else what it was; else `local`, if there is a `local.md`.
  If it named something the chat could not ask, it becomes `chat`, and the page says so once.
- The shipped folder `models/chat/` holds the parameters of every server that thinks. It gets another name
  (`models/server/`), so that the person's `chat.md` does not clash with it.
- If the person already has a `models/chat.md` of their own, the carried one is `chat-2`, and the pointer and the agents
  that meant the chat's model are moved to it.

**How.** Once, at the start, before the first page is drawn. In this order: write the file, read it back, write the
settings and the pointer, and last the mark `models/carried.json`. The old `settings.md` is not touched, so an older app
still finds it. Cut off in the middle, the next start does it again with the same result. The two stores are different
ones (the chat's may be Markdown or SQLite, and in the browser it is the browser's own), so it reads through the store,
never through a path. If it fails, the app uses `settings.md` as before and says so.

**The person's `models/*.md`** stay as they are and are read as they are. `models/looked.json` is no longer used and is
left alone. **A page of their own** that names a removed part is treated as any page with a mistake: said, and the
shipped one is shown.

**Keys.** The rule stays: never in a file, never in a log, never to another address. New: several are held, one for each
address, since several servers can now be kept. In the password store the name stays `dry: {address}`, so kept ones are
found. A kept key was forgotten when another server was picked; now it is forgotten when no model of yours is at that
address any more. That is a change, and the box's text says it.

**Agents set to a raw model name** of the chat's server go on: a name that is no file's is asked of the app's server, as
now. New picks are files' names only.

**A new file's name** is made from the model's name, with `-2` on a clash. The row shows the model's name.

**Servers of the `responses` kind** that are kept go on working for instances. Their row says "Only for an instance's
runs", and the kind is not offered when adding.

## 9. What is removed

| Kind | What |
|---|---|
| Pages | `ui/pages/settings/models.md`. The old address `settings/models` leads to `models`, for the go-to list, saved shortcuts and the tools |
| Screens | "Model and server" in Chat; the card "Connect a model" and the answer's settings in `chat/connect.rs` (looking and explaining move to the adding; the rest goes); `settings_screen` in `chat/draw.rs` |
| Settings | the cards "The chat's model" and "Models"; the element `models` there. Language, wake word, silence and mending stay, with one line leading to Models |
| Objects | `found-models`, `model`, `model-address`, `command-model`, `model-warning` |
| Components | found-model, kept-model, model-address-form, model-form, command-model-form |
| Code | `instances/models.rs`: the three forms, `look`, `looked.json`; `Settings` in `crates/chat` as the place the model is kept, once carried over (its reader stays for the carrying) |
| Tools | `save_model`, `keep_model`, `add_command_model`: the kind's five calls do it. `change_model`, `look_at_models` and `set_voice` stay |
| Words, en and es | the `connect.*` of the old card, `models.set-there`, `models.open-chat`, `settings.about-chats-model`, `settings.about-models`, `tiles.no-model`, `tiles.command-model`, `quests.open-chat`, and every "Settings, then Models" |

New: the page `models`, the elements `add-model` and `model-chip`, four preset folders, `models/server/`. The element
`models` keeps its name and moves. Kept as they are: the objects `model-tiles`, `models` and `asked-model`.

To be brought up to date with the code: `docs/models.md`, `docs/lifecycles.md` (12 to 14), `docs/one-structure.md`,
`docs/super-agent.md` (7), `docs/cli.md`, `docs/agent/`, the skill `app`, and the generated `docs/ui/reference.md`.

## 10. Who may change what

As today: adding, changing, removing and swapping a model is the person's alone. An agent may read and list them, and
never sees a key. It may say what it would change; the person presses. That holds most for a program: a file that says
which program to run, written by an agent, would be a way out of its sandbox.

## 11. The tests that hold it

*Carrying over*
1. Every line of an old `settings.md` is in force after it: the same request is built before and after.
2. An old file with lines missing keeps its old defaults (low, 0.2, 16,384).
3. The same from Markdown, SQLite and the browser's store.
4. Twice gives the same files. Cut after each step and started again, it ends the same.
5. With a `chat.md` of the person's own: `chat-2`, and theirs is unchanged to the letter.
6. The pointer, a pinned agent, an instance and the super agent's pick still find their model.
7. A key is in no file, setting or log afterwards.

*Looking and adding*

8. All tries forbidden: one sentence, with no port in it. One forbidden and one not running: the second is not hidden.
9. The order of section 4's table, each pair of neighbours.
10. Added with none in use: in use. Added with one in use: not. The only one found is used, unless it is a program that
    asks first.
11. Two servers with keys: each key goes to its own address only.
12. An address of either kind is told apart, with and without `/v1`; one with no list opens the name's box.

*Programs*

13. The build reads each preset, and refuses a bad one with its line.
14. Arguments reach a stand-in program one by one, also with a blank, a quote, `;` and `$()` in the prompt or a value.
15. The stand-in runs in an empty folder; Stop ends it and its child; `COPILOT_ALLOW_ALL` does not reach it.
16. `check` with exit code 1 and the right line: ready. Program missing: not offered. The three that cost: nothing runs
    before the yes. A person's `claude.md` wins over the preset.
17. On a Mac with `fm`, by hand or marked to be skipped: a short question is answered.
18. With `holds: 8192`, no request passes 6,000 and 2,048, also when a long chat is swapped to it, and the kept chat is
    unchanged.

*Page and words*

19. The menu's order, with Models after Agents. `settings/models` leads there.
20. No word in en or es says "Model and server" or "Settings, then Models"; the words API, endpoint and context are only
    in those shown under More. Every new key is in both languages.
21. The chip for an agent with its own model changes that agent only.
22. The kind's life test: list, read, save, set, remove, for a server, a program and a preset.
23. The page, the adding, the first screen and the chip's list at the check's widths, with nothing cut off at 375, and
    the whole way by keyboard.

## 12. The order to build in

Each step leaves an app that works.

1. The one store and the carrying over, with tests 1 to 7. Nothing to see changes.
2. The page, the chip and the adding for servers; the old places go in the same step, so there are never four.
3. Programs without a shell, the presets, `fm` first. Needs the 8K length from `dev/context`.
4. The other places' texts, the papers, the reference.

## 13. Not known

- **`codex`**: whether it reads files with those features off was not tried, so the page says it can. If "can read your
  files" is too much, this preset should be left out.
- **`copilot`**: what an empty `--available-tools` does is not said in its help; if it means none, use it.
- **How much `codex` holds**: its help names `codex debug models --bundled`, which lists its models without a prompt.
  That was not run, and nothing reads it: the row says "Not told". Nothing like it is in the help of the other two.
- **Whether `codex` and `copilot` give only the answer** on their output. Needs one real call each, on the person's
  account and with their yes. `claude` does: asked with the preset's arguments, its output was the answer and nothing
  else, and a warning about the sign-in stood on its error output, which whoever builds the asking must keep apart. With
  `--output-format json` it also says how much its model holds (`contextWindow`): a way to fill in what is "not told".
- **`fm` on a Mac** where the licence was not agreed to, or its model is switched off: what it prints was not seen.
- **iPhone, Linux, Windows**: whether the password store works there was not tried.
- **Safari**: the local network on an https page is taken from what the app does today, not tried again.

## 14. Settled, and as built

What the readers of the design found, and what came of it.

| | Found | Settled |
|---|---|---|
| 1 | "Added is not in use" took a press nobody would guess | **Use** always means it thinks from now on. A line says "large-3 thinks now", with "Back to large-1" |
| 2 | an agent set to a raw model name would ask that name of any new server | at the carrying over each such name becomes a file with the old server's address |
| 3 | a key that is gone left a dead end | a card with the key's box, "Go on" and "Use another"; also from the chip |
| 4 | another model of a server you have meant typing its key again | "More from models.example.com", asked with the key that is held |
| 5 | do runs of an engine swap too? | no: each keeps the one it began with. The page says how many, with one press that moves them |
| 6 | quests at work would go on elsewhere, or with much less, unasked | the chip says how many go along. You are asked once when the new one is elsewhere, holds less than half, or wants a key; "not for them" keeps the old one for them until they end (`models/kept-for.json`) |
| 7 | programs for the runs of an engine | not offered there: a run's tools are asked for in another form than a program answers in. Your own older `command:` files go on |
| 8 | three forms for one thing | one |
| 9 | a changed line of a program would keep the old yes | the yes is kept as the whole line (`{name}_agreed`), and no tool can give it |
| 10 | "8192" says nothing to a person | words that fit at once: what is left beside the answer and what is always sent, three words to four tokens; "Good for short tasks" up to 16,384 |
| 11 | a paired phone shows the computer's models as its own | the texts say "on this computer" and, on a phone, "on this device". Where work on another computer is steered, the card that asks for a model says "Work on … uses the models of that computer. Here, this needs one of its own.", and Home, which shows that work, has no such card |
| 12 | a target with one way still showed a list of ways | that way's form is open at once |
| 13 | the good sentences on what went wrong would be lost | all kept (`explained` in [look.rs](../crates/app/src/models/look.rs)). A refused key empties its own box only |
| 14 | with a program found, servers would be hidden | servers first, programs below under a line of their own, and "Look again" stays |
| 15 | two lists, "In use" and "Your models", show each model twice | one list under Thinking, Hearing and Speaking, the one in use first. While you add, nothing else is shown |
| 16 | "What the model is sent" lost its button | the line with the prompt's length is the button |
| 17 | an older app was said to go on with the old file | not promised. The carrying over is done as the state is opened, and doing it twice changes nothing |
| 18 | the password store was asked at every start | a key is read when its model is first asked or picked, and never by `--check` |
| 19 | a server with no list | its name is typed, the kind is picked by one of two buttons, and it is asked one short thing before a file is kept; how much it holds is asked then too. The same behind "Another one, not in this list": a server may keep a model out of its list and answer for it all the same |
| 20 | sentences in the code still named the old places | they name the page Models; a test reads the code, the pages and the words for the old names |
| 21 | the form for a program asked for two boxes | one: the line as you would type it |
| 22 | leave out what few need | **partly refused.** "Write its file" is left out: every part of the app is a file on the page "Every part" already. Fetching what hears and speaks stays, but in its own group and not among the ways to add. All four presets stay, though three send words out and cost: they are the four the person named, and each says what is left before it is used |
| 23 | hard words | none of API, endpoint or context on the page |

**Otherwise than drawn.** The chat's settings are carried to `models/chat.md` as section 8 says. The shipped parameters of
every server that thinks are one file, `models/server.md`. `save_model` and `add_command_model` are still answered as old
names of `save`, so that a person's scripts go on; `keep_model` is gone. A length a server names is written into the
model's file as `says_holds`, beside `holds`, which is what was filled in beforehand; whether it takes
tools, as `takes_tools`. "Already yours" is said only when
nothing new was found. There is no closed line "Not here".

**Programs.** [program.rs](../crates/engine/src/inference/program.rs) asks one, behind the same abstract as the servers: for the
chat, the super agent and those it makes.

- **It is waited for as long as it works.** Only Stop ends it: it is told to end, and one second later killed, with all it
  started. What made itself a group of its own is not ended with it. If the app itself is ended, the program ends its answer
  alone, and its empty folder stays with the system's temporary files.
- **How long its answer may be** cannot be told to it. That room is only kept free.
- **It sees a picture where its file says how** (`picture`, `picture_says`): the picture lies as a file in its empty folder
  while it runs. `fm`, `claude` and `codex` each said what was in one (2026-12-24); `copilot` said that no model was
  available to the account, so its way is from its help alone. One that fails with the picture is asked again in words.
- **In a page and on a phone** none is offered, and one that is picked says that it runs on a computer.
- **`fm` can be picked, and is small.** It shows whether what a prompt holds is short and clear enough. What it is good for is
  in [baseline.md](baseline.md).
- **None is begun without a yes.** A tool or a script that names one is told to have the person say it on the page Models. There
  its row has the button for it.

## 15. After somebody tried it who had not seen it

- **What a server lists is not always a model to talk with.** One that turns documents into text stood in the list, was used, and
  sent the chat round without end. What a list itself says is something else is left out (`is_no_chats` in
  [local.rs](../crates/engine/src/inference/local.rs)). One that says nothing of itself is offered. And whoever is asked: the same
  answer with no call in it, three times running (`same` of the cycle), ends the request. The chat then says that the model does
  not answer as an agent must, with what came behind "Why".
- **The chip adds in place** on Chat and Super agent, also while a model thinks.
- **An address may be typed without its beginning:** `127.0.0.1:1234` is asked by http, any other by https.
- **A length the old app filled in by itself** is carried over as the file's own, so that what the server says comes first.
- **"Back to …" stands where the swap was made**, until the next message, another agent or another page.
- **Not done:** a reply's Markdown is drawn as it was written. The library's view for it would also fetch any picture a reply
  names, so what the chat holds could leave by an address. That wants a design of its own.

## Programs from a browser's page

A page runs no program and reaches no server beside the computer that serves it. The question is where this runs, so a
page that is paired with a computer asks that computer (`crates/app/src/models/paired.rs`; there `src/serve/thinks.rs`):

```text
  page: Add a model ──► GET /v1/thinks ──► "Programs on <computer>": there or not, version, signed in or not
                   ──► GET /v1/thinks/servers ──► the models of servers beside it
  Use ──► the same question, with the computer's name in it, and the line it would start
      ──► POST /v1/thinks/allow ──► the yes is kept there, for that very line
      ──► models/claude.md in the page: api chat, address https://<computer>/v1/thinks, key: asked
  a chat, a role, a task ──► POST /v1/thinks/chat/completions ──► the program starts there ──► its answer
                             the page goes away, or stops ──► the program is ended
```

- The key of that address is what the page is paired by. It is in no file of a model, and nobody types it.
- Only a device with the remote control may say yes or ask: a program answers on the person's account. Every other
  paired device sees the rows, and why it cannot add them. No switch changes that (`Wants::WorkAsYou`).
- A request names a program the app ships or a server that is looked for by itself, never an address or a line.
- Whether somebody is signed in is what the program's own command says by how it ends (`signed_in` in its file). What
  that command writes is not read.
- A page with no computer offers none, and says why.
- The program is given words alone: no tools of a server's kind. Its answer comes whole, not in pieces.
