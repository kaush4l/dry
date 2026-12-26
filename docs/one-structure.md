# One structure

How every kind of thing in the app is kept and changed. This is the plan of
2026-12-23; a part that is built says so.

## The idea

Everything a person sees or steers is a **thing** of a **kind**, kept as a file
under a name, and a value in it has a **key**. Code points at the name and the
key and never at the value, as a translated program points at `chat.send` and
not at "Send". To change a part is to change what stands behind its key.

    kind/name#key        theme/Sea#dark.color-accent
                         word/en#chat.send
                         request#shorten-at

- **A kind is declared once**: its name, what it is, where it is kept, what the
  app ships, how it is checked, which calls it has, who may see it and who may
  change it, and an example. Adding a kind is adding that declaration.
- **The same few calls work on every kind**: list, read, create, update, delete,
  and set one key.
- **Yours goes over what ships.** Deleting yours brings the shipped one back.
- **Nothing is kept unchecked**, and a refusal names the line.
- **One test goes over every kind** through its whole life, on files and on the
  database. A new kind is tested by being declared.
- **One skill teaches it.** Its table of kinds is held to the declarations by a
  test, so it cannot go stale.

## What a request does is a file

The code is the skeleton: it runs the steps in their order. The numbers and the
sentences stand in `request.md`, each behind its key, each number with the
range it may have. The order of the steps, the sandbox and the questions to the
person stay in code. There is no limit of steps.

## Rules that hold

1. Who may do a thing is asked at one door, whichever call it came by. A kind
   has three marks: see, change, and remove. A mark somebody wrote for one of the
   old tools holds for what that tool did, and for nothing else.
2. A change by which an agent can do more than before, or waits for the person
   less, is always asked about: by create, update, set and delete alike. What
   it can do is compared before and after, not the lines.
3. What is shown before a yes is made on a trial and leaves what is kept alone.
4. Which model is asked, and the marks themselves, are the person's to change.
5. Names and files people have go on working. When one value of a Markdown file
   is changed, the comments and the order of its lines stay. A TOML file is
   written whole: its comments do not stay.
6. A person is asked for no choice of model or skill that has a sensible
   answer. The rest stands behind one place.
7. The app is one request's to change at a time, whichever call the
   change came by. What a call would change is found on the same trial that makes
   the question, so there is no list of calls to keep.

## Who is at work

Each fact is known in one place, and whoever needs it asks there.

| the fact | where it is known | who goes by it |
|---|---|---|
| which agent of the chat answers now | `ink::at_work` ([ink.rs](../crates/app/src/chat/ink.rs)), for each store | what may not be removed now, the turn to change the app, the Agents page |
| who works on a mission, and what each waits for | its record, `missions/{name}.md` ([mission/mod.rs](../crates/chat/src/mission/mod.rs)); it stays after the app was closed | who works next, what may not be removed now, the page |
| whether a model answers it, or a command runs, at this moment | [moment.rs](../crates/chat/src/quest/moment.rs), and for other windows [hosting/missions.rs](../crates/app/src/hosting/missions.rs); never in a record | what the page draws as at work, and nothing else |

## The order

| part | what | state |
|---|---|---|
| A | the notice of a waiting change has its two buttons; the engines of the person are listed and copied; comments stay when a value changes; the unused loop is gone | built |
| B | text styles and icons behind keys | built: a text style is a few values of a theme (`font-scale-title`), named in `crates/app/src/text.rs`; which picture a sign is stands in `ui/icons.md`, which only the app ships |
| C | the request, and the quest, as files | built: `cycles/request.md` and `cycles/mission.md` of the chat, and `## request` in an engine's file. Every key, with its range, and what stays in code: [lifecycles.md](lifecycles.md), sections 2 and 14 |
| D | the kinds, `set`, the skill, the test over every kind | built: twenty kinds in `crates/app/src/kinds.rs`, what the app keeps and what an agent is made of; one of them, `list`, is written by the app as three others (an object, a card and a page), so one call and one question make something the person keeps, with one test that takes each through its whole life; what everyone can do is compared before and after a change; the table in the skill app-change is held to the kinds by a test. The person has all of it on the page Settings, Every part, which names no kind, nor does what `--check` lays out of it. [lifecycles.md](lifecycles.md), section 8 |
| E | words: the person's own over the shipped, and keys for the words in pages | built: [lifecycles.md](lifecycles.md), section 15. A language's words are a kind of D too, `word`; the names of the signs' pictures are not |
| F | what a person is asked less | built: below |

## F, as built: what is asked for, and where the rest stands

What need not be chosen is one press away, never gone.

| page | asked for | behind one press |
|---|---|---|
| Any page, no model | one press, "Add a model": the one model there is taken, several are listed | "Type an address": another server's address and its key; which kind of server it is, is found by asking |
| Models | which one is in use | "Settings" of each, and "Remove", which asks once |
| Chat | your words | the chip with the model's name: another model, or one to add; the line "Prompt length": what the model is sent, in a tab with the chat |
| Chat, which agent | nothing, until there is an agent of your own or another than `chat` was talked with; then the strip is there | the page Agents, "Chat with it" |
| Home | the first words of a run, given to the helper | "More": the other engines, a folder of yours |
| Agents | description, instructions, memory | "More": how it thinks, what it can use, how it works. It opens by itself when something there is wrong |

- **The look** asks `/models` at five ports of this computer, with no key, and only after the press: 1234, 8000, 8080,
  8873, 11434. What a list itself says is no model to talk with is not offered. A phone does not look, nor does a browser that lets no page reach its own computer: there the form for an
  address is open at once.
- **What stands behind a press is checked too:** `dry --check` draws it open.
- **That the prompt is shown** is not kept: after the app was closed it is put away again.
