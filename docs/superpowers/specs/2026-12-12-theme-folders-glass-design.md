# Theme folders, glass surfaces, and the reactivity check

2026-12-12. Builds on `2026-12-09-md-pages-design.md`.

## 1. A theme is a folder

A shipped theme is one folder in `themes/`. Besides its tokens it may carry
three more files; each is optional, and each says only what the theme
changes. The build checks every one as strictly as `ui/`, and compiles it in.

```
themes/corporate/
  theme.md        tokens: colours, sizes, pictures   (as before)
  layout.md       the frame: only the regions and keys it changes
  components.md   the look each element takes when a page names none
  data/<place>/   records shown in <place> while the theme is shown
  *.jpg, *.png    the pictures its tokens name       (as before)
```

### layout.md

The grammar of `ui/layout.md`. A section is a region; a line is one of its
keys. What is left out stays as `ui/layout.md` says. The result is checked
with the same rules (`min ≤ width ≤ max`, an overlay is not resizable, ...).

```markdown
Flat and wide: the left column is fixed, the right one floats.

## left
- width: 200
- resizable: no

## right
- overlay: yes
- resizable: no
```

### components.md

One section, `## looks`: an element, and the look it takes in this theme
when the page did not pick another. An element's first look (its file's
`## looks`) stands for "the theme's": a page that writes `card` gets the
theme's card; a page that writes `card.outlined` gets an outlined one in
every theme.

```markdown
Thin edges, square corners.

## looks
- card: outlined
```

### data/

`data/<place>/<id>.md`, as in `ui/data/`. The place must be kept by an
object and must not be live. While the theme is shown, its records come
after the place's own; nothing of them is saved, and a save never writes
one. Records keep the theme's own ids.

### What it is not

- A theme does not bring pages or new components: those are compiled, and a
  theme changes while the app runs. A theme restyles and refills; the
  skeleton stays the app's.
- A theme saved at runtime (`save_theme`) carries tokens and pictures only,
  as before. Saving a layout, looks or data is later work.

## 2. Glass surfaces

Rules (Apple's materials, held to what GPUI can draw):

1. **Layers, back to front:** background picture → the work canvas (the
   only frosted glass: it shows the blurred picture) → surfaces on it →
   controls on those. Each layer is lighter and nearer than the one under it.
2. **No glass on glass.** GPUI has no backdrop blur, so only the canvas
   frosts. A surface on it is a *tint*: translucent `color-card`, so the
   frost shows through it.
3. **Light catches the top edge.** A surface has a 1 px rim (`color-glass-edge`)
   and a bright inner line along its top (`color-highlight`): the specular edge.
4. **Thicker reads nearer.** Depth is a shadow: a card casts a small soft
   one; a floating column, the canvas, a popover a larger one.
5. **Concentric corners.** A surface's corners are its container's less the
   space between them (`glass::inner_radius`).
6. **Vibrancy:** text on a surface uses the theme's text colours; colour sits
   on solid fills (buttons, tags), never on the translucent tint itself.

So `card` gains a first look, `glass`, drawn by these rules: the default
everywhere a theme's `components.md` does not say otherwise. One new token,
`color-highlight`.

## 3. The reactivity check

`dry --check` already draws every theme in every variation. It now does so
for every page, at five canvas widths (1280, 1024, 768, 600, 375): the page is
laid out at that width inside the window, every element's box is recorded,
and an element whose box leaves the canvas across fails the check with its
page, theme, variation, width and id. Exit code 1 on any failure.

The window itself is not resized: GPUI resizes a window later, from the
system, so a check that waits for it would not be repeatable.
