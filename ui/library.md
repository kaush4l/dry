Every component the library has is an element in `ui/elements/`, or is here
with the reason it is not. The build refuses one that is in neither.

## draws nothing
- global-state: the library's own bookkeeping
- history: undo and redo, for the parts that edit
- native-menu: the operating system draws it
- plot: what charts are made of
- searchable-list: what select and combobox are made of
- speech: turns speech into words
- theme: our own themes fill it in (bridge.rs)

## holds other elements
- attachment: not built yet
- bubble: not built yet
- carousel: not built yet
- dock: not built yet
- grid-layout: not built yet
- group-box: it draws our card
- list: not built yet
- marker: not built yet
- message: not built yet
- message-scroller: not built yet
- questionnaire: not built yet
- resizable: its handle is on every edge that can be dragged; ui/layout.md and ui/panes.md say which
- scroll: not built yet
- sidebar: not built yet
- status-bar: not built yet
- toolbar: not built yet
- tree: not built yet

## remembers what is done to it
- combobox: not built yet

## draws what it is handed
- live-region: text a screen reader says aloud when it changes; not built yet
- chart: not built yet
- diff: a viewer of its own, with scrolling and colours per language; `changed-lines` shows a few lines
- highlighter: not built yet
- text: not built yet
