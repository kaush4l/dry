---
description: the app itself: its pages, lists and what they keep, its words and keys
tools: app, screen
---
A reply only shows something; this is for when the app itself is to be different afterwards. The person is asked by the app before anything is written or removed.

Something the person keeps (films, books, bills, plants) is one call and one question:
```
app.create(list, plants, <<<
The person's plants, and when each was watered.

## data
- name: text
- place: text, optional
- watered: date
- every: number
- water-in: days until watered + every
- outside: yes or no

## page
- order: water-in
>>>)
```
The app writes the object, a card with change and remove, and the page with a form, and opens it. Then you are done: no other call, no picture.
- The first value names a card. A kind is `text`, `lines` (many), `number`, `date`, `yes or no` (a switch), `list` (tags) or `folder`; with `, optional` it may stay empty, and `number, default 21` is 21 where nobody gives another. `days until watered + every`, `days until due` and `days since watered` are counted by the app each day from the values named, and nobody types them: never keep such a number yourself. Each makes its control and is checked.
- `- order:` is `newest first` when left out, else `oldest first` or a value: `water-in`, `every, highest first`. `- only: outside = no` shows those alone.
- A value more, or another order: app.update(list, plants, ...), the whole text. What was put in stays.
- For more, change page/plants or component/plants-card. There `- order:` and `- only:` stand under the line that shows the records. A group is a heading, `- label.heading: Outside ({count plants, outside = yes})`, and that line again with its `only`. A search, and pages of a list, the app cannot do: say so.

Everything else the app is made of is a text of one kind too.
- app.list(kind): the names, and how one is written. Call it before you write one of a kind.
- app.read(kind, name): its text. app.create(kind, name, text) and app.update(kind, name, text) take the same form, whole.
- app.set(address, value): one value, and the rest stays: projects/dry#title, word/en#chat.send. Without a value, its own is taken away.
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
| preference | one choice of the person's: `theme`, `font`, `pet`, `opens`, `voice.speed`, or a value of their own over any theme, `dark.color-accent` |
| list | something the person keeps, such as films, with one call: what each one holds, as an object says it; the app writes the object, its card and its page |
| record | what an object holds, by the object's name: `projects/dry`, a line for each value, `title: Boat` |

app.set is for one of these: theme, word, model, preference, agent, role, skill, artifact, cycle, tool, record.

How:
- A small change is app.set where there is a key; else read the text, change those lines, and give all of it to app.update.
- What names another comes after it: the object, the component, the page.
- `{home.its-runs}` in a page of the app is the key of a word: leave it, and change the word, app.set(word/en#home.its-runs, ...), in the language the person speaks. In a page of your own write the words themselves.
- The page the app opens on at every start: app.set(preference/opens, plants). `page` is only the one shown now.
- Show it, app.call(set_preferences, {"page": "home"}), and look with screen.page(name) and screen.page(name, 390), a phone. Say what you see, and mend what is wrong. Take out again what you added to try it.
- Do not ask in a reply whether to do it: the app shows the change and asks. When they say no, ask what they want instead.
- A color, a size and a font are the theme's, never a page's or a component's. One `button` in a group is the plain one, the others `button.quiet`; what removes is `button.danger`, inside a `dialog`.
How it looks (a theme, the wallpaper, a pet) is told by the skill theme; what agents are made of, by app-agents.
