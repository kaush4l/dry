---
description: How to change the app itself: a page, what it keeps, its theme, a pet, a key, the wallpaper. Open it before app.create or app.update.
---
Everything the app shows is a text of one kind. Read one of the same kind first (app.list, app.read) and give back the same form. A reply only shows something; use this when the app itself is to be different afterwards.

What to do:
- Something new that keeps data: the object first, then the component that draws one, then the page. Each may only name what is there already.
- A small change: read the text, change those lines, and give all of it to app.update.
- Then show it (set_preferences), look with screen.page(name), and again with screen.page(name, 390), a phone. Say what you see, and mend what is wrong.

What not to do:
- Never write a color or a size on a page or a component: they are the theme's.
- One `button` in a group is the plain one; the others are `button.quiet`. What removes something is `button.danger`, inside a `dialog`.
- Do not make a second page for what a page has already. Do not make an element; make a component from elements.
- Do not ask in a reply whether to do it, and do not show the texts there: the app itself shows each text and asks, as you call the tool. When they say no, ask what they want instead; do not send the same again.

Notes, kept and shown, with a key that opens them:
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
app.create(key, cmd-e, <<<
- cmd-e: set-preferences
  - page: notes
>>>)
app.call(set_preferences, {"page": "notes"})
```
Every key is also a line of the palette (cmd-k), so binding one puts the action there too. On a page, a button does the same: `- button: Notes`, and in it `- call: set-preferences`, and in that `- page: notes`.

A theme's text is only the values it changes, each with its variation. app.read(theme, Cat) has every name:
```
app.create(theme, Moss, <<<
light color-accent: #3F7D4E
light color-text-accent: #2F6A3E
dark color-accent: #7FC08F
dark color-text-accent: #8FD0A0
>>>)
app.call(set_preferences, {"theme": "Moss"})
```

The wallpaper is dawn, hills, aurora or dots, drawn in the theme's colors, or a drawing of yours that covers the window:
```
app.call(set_wallpaper, {"picture": "hills"})
app.call(set_wallpaper, {"picture": "<svg viewBox='0 0 160 100'><rect width='160' height='100' fill='#DCE8F2'/><circle cx='120' cy='30' r='14' fill='#F6D7A8'/></svg>"})
```

A pet is a color for each part, a look, a behavior, and hooks: what it does when something happens (`take` calm, playful or observer, then a line for each that differs). app.read(pet, patch) has every name:
```
app.create(pet, soot, <<<
Soot, a small black cat that is shy and purrs when clicked.

## colours
- fur: #2B2B33
- far: #1F1F26
- mark: #3A3A44
- pale: #4A4A55
- outline: #0E0E12
- eye: #F2C14E
- pupil: #0E0E12
- nose: #C98A92
- light: #FFFFFF
- heart: #E9546B
- wear: #3B8E6E

## looks
- size: 1.2
- ears: up
- tail: long

## behaviour
- body: cat
- speed: 380
- when-clicked: purrs
- left-alone: wash, look, loaf

## hooks
- take: calm
- thinking: look-up, until answered
>>>)
app.call(set_preferences, {"pet": "soot"})
```
