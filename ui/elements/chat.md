A chat with one agent (crates/chat), picked in its strip: its messages,
each step of its work a line, and the box that says the next thing, whose
button stops it while it works. Beside them, its work when it has phases
or a folder: each phase, the checklist of the one it is in, and the files
there, the open ones marked. An agent with a folder has a project: its
files, each opened in an editor by a press; a live preview of the app it
runs, when something in its instance answers on a port; a terminal in its
folder; and what goes on there, to be suspended or stopped. The tab Prompt
has everything the model would be sent if it were sent now, following what
is typed: the rendered prompt, its template, the system prompt and
response, the inference, and the tools and skills.
Until something is said, one sentence says what this is, with three
requests to begin with; until a model is connected, the card that connects
one is there too. A screen of its own has that card again, and how the
model answers: how hard it reasons, and the context length the prompt is
measured against (64K when none is set). On a computer its files are in
`state/chat/`; in a browser, in the page's storage; the key is in neither.
The model is the only thing it asks over the network, and nothing is asked
before a press. It takes the height its column has left, as the workspace
does. Where there is room for `project` across, the files are at the left,
the terminal under the middle, and the messages at the right; with less,
the messages have one pane beside them; and where not even two fit,
everything is a tab, one at a time.

## measures
- least-height: 420
- talk: 280
- inspect: 320
- project: 940
- tree: 200
- project-talk: 300
- under-height: 220
- form: 640
- picture-height: 320
- mockup: 480
- pinned: 260
