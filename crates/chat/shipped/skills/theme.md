---
description: the app's look: its themes, colours, fonts, wallpaper, pet
tools: theme, screen, app.read, app.set, app.create, app.update, app.call
---
Do what was asked, with the fewest calls:
- Another theme, or its light or dark: theme.list, then theme.apply or theme.apply_specific.
- One colour, size or font of a theme: app.set(theme/Moss#dark.color-accent, #112233). Without a value, its own is taken away. Read its text first, app.read(theme, Moss), for the names and what they are now.
- Several at once, or a theme of your own: app.update(theme, name, text) or app.create(theme, name, text), a line for each value, `dark color-accent: #112233`. Those you leave out stay.
- Of the person's own, over any theme: app.set(preference/font, Amarante), app.set(preference/dark.color-accent, #112233).
The app shows the change to the person and asks them itself: do not ask in a reply whether to do it. When they say no, ask what they want instead.
Then take a picture, screen.viewport, and say what you see, not what you expect.

A theme or a pet is shown as a page is, by set_preferences: {"theme": "Moss"}, {"pet": "soot"}. The wallpaper is dawn, hills, aurora or dots, in the theme's colors, or a drawing of yours that covers the window:
```
app.call(set_wallpaper, {"picture": "<svg viewBox='0 0 160 100'><rect width='160' height='100' fill='#DCE8F2'/><circle cx='120' cy='30' r='14' fill='#F6D7A8'/></svg>"})
```

How text looks is a line of the theme for each style: title (a page's name), section, heading, label (a card's title), small, note, stat, figure, clock and body (all text).
- `font-scale-title: 1.6x`: its size, times all text's (`font-size-body: 16`, in px).
- `font-weight-title: bold`: thin, light, regular, medium, semibold, bold or black. Not small and note.
- `line-height-title: 1.2x`: a line's height, times its letters. Only body, title and clock.
- `font-family-body`, `font-family-title`, `font-family-code`: a font installed here; `same` for the title is all text's. The font the person picked (`set_preferences`, `font`) is over it; `""` gives the theme's back.
