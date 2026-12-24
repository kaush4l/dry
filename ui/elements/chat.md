A chat with one agent (crates/chat): its messages,
each step of its work a line, and the box that says the next thing, whose
button stops it while it works. Beside them, its work when it has phases
or a folder: each phase, the checklist of the one it is in, and the files
there, the open ones marked. An agent with a folder has a project: its
files, each opened in an editor by a press; a live preview of the app it
runs, when something in its instance answers on a port; a terminal in its
folder; and what goes on there, to be suspended or stopped. The strip that
picks another agent is there once there is one of the person's own, or
another than the first was talked with; until then the page Agents leads to
the others.
Until something is said, one sentence says what this is, with three
requests to begin with; until a model is connected, the card that connects
one is there too. Beside the button that sends are three more. One dictates: the words appear
in the box as they are said, those not finished yet in a quieter colour,
under a waveform of the microphone, and the model mends them every few
seconds and at the end, never a word the person changed; undo takes it
back. One listens all the time for the wake word, and sends what is said
after it. One reads replies aloud, with the speed and the voice beside it
while it does. Each says why when this device cannot.
That card looks for a model's server on this computer with one press, and
takes its one model or lists them; another server's address, its key and its
kind of API are behind "more".
A screen of its own, behind the button "Model and server", has that card again;
how the model answers, closed until it is opened: how hard it reasons, and the
context length the prompt is measured against (64K when none is set); and a button that
shows, in a tab with the chat, everything the model would be sent if it were
sent now, following what is typed: the rendered prompt, its template, the system
prompt and response, the inference, and the tools and skills. On a computer its files are in
`state/chat/`; in a browser, in the page's storage; the key is in neither.
The model is the only thing it asks over the network, and nothing is asked
before a press. It takes the height its column has left, as the workspace
does. Where there is room, the files are at the left, the terminal under
the middle, and the messages at the right; with less, the messages have
one pane beside them; and where not even two fit, everything is a tab, one
at a time. How large each of these opens, and how small it gets, is in
`ui/panes.md` (`chat-...`): every edge between them can be dragged, and the
files and the terminal can be put away.

## measures
- least-height: 420
- form: 640
- picture-height: 320
- mockup: 480
- voice-width: 144
- voice-height: 20
