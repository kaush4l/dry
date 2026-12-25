---
description: How to change the app itself: a page, its theme, a pet, a key, and what an agent is made of (skills, tools, phases, the file of a request). Open it before app.create, app.update or app.set.
---
Everything the app is made of is a text of one kind. A reply only shows something; use this when the app itself is to be different afterwards.

- app.list(kind): the names, and how one is written. Call it before you write one of a kind.
- app.read(kind, name): its text. app.create(kind, name, text) and app.update(kind, name, text) take the same form, whole.
- app.set(address, value): one value, and the rest stays. The address is kind/name#key, as in theme/Moss#dark.color-accent, agent/chat#skills or request#shorten-at; app.read(kind, name) shows the keys. Without a value, its own is taken away.
- app.delete(kind, name): what the person has of their own is removed. Over one the app ships, that puts back what it ships. A record or a key that is still as it ships is taken away itself; any other stays.

| kind | what it is |
| --- | --- |
| page | what goes where on one page of the app |
| component | how one record looks |
| object | what a record holds |
| element | what the app's own code draws, and pages are made of. Write a component of them to have something new |
| pet | what lives beside the page |
| theme | how everything looks; its text is a line for each value, `dark color-accent: #112233`, and saving one sets the lines given over those it has |
| key | what a chord calls, by the chord's name; with no name, the person's keys file whole |
| prompt | what the shell in the app's own Linux machine writes before each command; there is one, so it has no name |
| word | what the app and its pages say in one language, by the language's code, `en`; `{chat.send}` in a page stands for the word behind that key. The person's own has only the lines they say another way |
| model | who thinks, hears or speaks: a server by its address, or a program by its line, and how much it holds; never its key |
| preference | one choice of the person's: `theme`, `font`, `pet`, `opens`, `voice.speed`, or a value of their own over any theme, `dark.color-accent` |
| agent | who the person chats with: the tools it has, its skills, and how it works |
| role | who the super agent gives an item of a quest to; the same lines as an agent |
| skill | what an agent can read when it needs it; it has those its line `skills` names |
| artifact | tools, skills and a text that belong together; an agent has them all by its line `artifacts` |
| phase | one stage of an agent's work: its goal, and what is ticked before it ends |
| response | the keys of a model's answer, each with what stands behind it |
| cycle | the numbers and the sentences of work that goes round. There are two: `request`, from what a person says to the reply, and `quest`, how a quest is watched. A key left out is as built in |
| shape | how the work on an item of a quest goes: its numbers, and what who makes it is told. There are three: `once`, `round-by-round` and `side-by-side`; the code reads from the item which it has. A key left out is as built in |
| engine | what an instance runs, for work beside the chat: its tools, its phases and its prompt |
| record | what an object holds, by the object's name: `projects/dry`, a line for each value, `title: Boat` |

app.set is for one of these: theme, word, model, preference, agent, role, skill, artifact, phase, cycle, shape, record.

What to do:
- A small change: app.set where there is a key; else read the text, change those lines, and give all of it to app.update.
- Something new that keeps data: the object first, then the component that draws one, then the page. A skill first, then the agent that names it. Each may only name what is there already.
- `{home.its-runs}` in a page of the app is the key of a word. Leave it there, and change the word: app.set(word/en#home.its-runs, ...), in the language the person speaks. In a page of your own write the words themselves.
- Then show it (set_preferences), look with screen.page(name), and again with screen.page(name, 390), a phone. Say what you see, and mend what is wrong.

What not to do:
- Do not ask in a reply whether to do it: the app itself shows the change and asks, as you call the tool. When they say no, ask what they want instead; do not send the same again.
- Never write a `model` line, nor a program an engine starts: they are the person's to choose. Adding, changing and swapping a model is theirs too, on the page Models: name it, and what you would pick. Give an agent the tools it needs and no more: each one more is asked about.
- Never write a color, a size or a font on a page or a component: they are the theme's. Make a component from elements, not an element.
- One `button` in a group is the plain one; the others are `button.quiet`. What removes something is `button.danger`, inside a `dialog`.

Notes, kept and shown:
```
app.create(object, notes, <<<
A note of the person's.

## data
- title: text
- about: text, optional
>>>)
app.create(component, note-card, <<<
One note: its title, what it says, and a way to remove it.

## layout
- card: {title}
  - label: {about}
  - dialog: Remove
    - label: {title}
    - button.danger: Remove
      - call: remove
>>>)
app.create(page, notes, <<<
The person's notes, and a form for a new one.

## content
- page-title
- form: notes
  - button: Add
- grid
  - note-card: notes
    - empty: No notes yet
>>>)
app.call(set_preferences, {"page": "notes"})
```
A theme or a pet is shown the same way: {"theme": "Moss"}, {"pet": "soot"}. The wallpaper is dawn, hills, aurora or dots, in the theme's colors, or a drawing of yours that covers the window:
```
app.call(set_wallpaper, {"picture": "<svg viewBox='0 0 160 100'><rect width='160' height='100' fill='#DCE8F2'/><circle cx='120' cy='30' r='14' fill='#F6D7A8'/></svg>"})
```

How text looks is the theme's too. Its styles are title (a page's name), section, heading, label (a card's title), small, note, stat and figure (numbers), clock and body (all text), and each value is a line of its own:
- `font-scale-title: 1.6x`: its size, times all text's (`font-size-body: 16`, in px). All but body have one.
- `font-weight-title: bold`: thin, light, regular, medium, semibold, bold or black. All but small and note have one.
- `line-height-title: 1.2x`: a line's height, times its letters. Only body, title and clock have one.
- `font-family-body`, `font-family-title`, `font-family-code`: a font installed here, by its family's name; `same` for the title is all text's.
The font the person picked (`set_preferences`, `font`) is shown over the theme's; `""` gives the theme's back.
