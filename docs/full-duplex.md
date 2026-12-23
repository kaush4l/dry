# Talking while the agent works

2026-12-23, read against commit 6a7807e. The app's code was not changed. What is measured here comes from
[`experiments/talk`](../experiments/talk/README.md); what is read has a link and a date at the end.

**The answer in short.** The conversation is closed today because of one missing thing, not because of the model:
nothing said during a request has a place to go. Give a request an **inbox** and it is open. The engine needs no
change for it: an inbox can be one of the app's parts, named `talk`, that an agent has when its file says
`tools: files, talk`. Acknowledging and status come from code, at no cost. A second, light request that answers
for the worker (the **speaker**) is worth having for questions, but only on a server that does not make it wait.
Voice is then a change of where words come from and go to. A model that listens and speaks in one stream
would take the speaker's place, and the inbox would stay as it is.

## 1. The life of a conversation

```text
 the person: typed or spoken ✋
   │
   ▼
 Is a request running? ──no──► it is a new request ───────────────┐
   │ yes                                                          ▼
   ▼                                                     ┌──► the prompt: # Context has all that was read
 in the inbox, shown as heard (code, 0 ms)               │        │
   │                                                     │        ▼
   ├──────────► the speaker, if there is one             │    the model writes: first what it is about to do,
   │            sees: the last 8 things said, and        │        │          which is shown (it is in the answer)
   │            Work {task, phase, step, last actions}   │        ▼
   │              ├─ answer ► said; nothing waits for it │    before each action: is anything unread?
   │              ├─ pass   ► said; stays in the inbox   │        ├─ yes ► the action is not done ─┐
   │              └─ stop   ► said; the work is stopped  │        ├─ no  ► done; Work is told      │
   │                   ✋ speak over it: it is silent      ├────────┴────────────────────────────────┘
   └──────────► unread, until ───────────────────────────┘        │ a reply, and nothing unread
                                                                  ▼
  kept: what the person said, the reply.                        the reply ► the inbox is closed; what comes
 not kept: heard, status, what the speaker said.              later is a new request
```

Two things run at once, and they share only two small objects: the inbox and `Work`. Each is a future that
spends its time waiting for a server. So "async and many threads" is a choice of the place, not of the design: on
a computer each has a thread, in a page both take turns on one, and the same tests pass both ways.

## 2. What was weighed

| Part | Verdict | Why |
|---|---|---|
| **Inbox**, read between steps | **Take it first** | It ends the loss of words (`agent-gaps.md` 3.5, muddle 7). The engine has the three hooks it needs: `Live::refresh` before each prompt, `Live::context` in # Context, and an app's own `reply`. |
| Read before each **action**, not only each step | **Take it** | One answer can hold many calls, and a call decided before "not that one" should not run after it. It costs one model call when it happens. |
| **Acknowledge** as a tool | **No** | The model can only call it after it has read the words: seconds later, and it costs a step. Code knows at once that they are in the inbox. |
| **Status** as a tool | **No** | The engine has every fact. And your "short summary of what we decide in this step" is already paid for: it is the `think` key, or the sentence Glimmer writes before the keys ("Summing up the anchor next"). |
| `talk.say(words)` | **Take it** | How the worker answers a question and works on. Without a speaker this is the only way. It costs the worker a step. |
| **Speaker** | **Take it third, off unless named** | It earns its cost in one case: a question while a step is long. It must never stand between the person and the worker: words go into the inbox first, and an answer only means that nothing waits for them. The worker still reads them, marked as answered, because a weak speaker takes corrections for questions (section 3). |
| A planner, roles, a team | **No** | The speaker has no tools, no loop, no memory and no say over the plan. It is one request with three possible first words. |
| Breaking off the step being written when words come | **Not now** | It saves the rest of one step, and throws away what was written, for a question too. |

**Who may speak when.** The person always. The speaker only when spoken to. The worker with `talk.say` or its
reply. The status line is seen, never spoken, unless eight seconds pass in a spoken talk with nothing said
(AmphionLive trained on the same spacing). A person who begins to speak silences whoever speaks.

**What a cancelled sentence leaves behind.** What it did stays done: its act counts from the first word. What was
heard of it, up to the word, is kept as "you, interrupted: …" for the speaker's next prompt. The rest never was. It
reaches neither the history nor the worker. (OpenAI's Realtime API does the same: it cuts the item where the listener
stopped hearing it.)

## 3. What was measured

A worker (Glimmer 30B) sums up five notes, one file each, while words are thrown in. **The server was shared with other
builders all night**, so times are what a busy server gives, not what the design costs. One to three runs of each kind:
enough to see that it works, not to rank anything.

| Question | Measured |
|---|---|
| Said → shown as heard | under 1 ms, by code |
| Said → the worker has read it | 3 to 23 s, middle 12 s (15 corrections): the rest of the step it was in |
| Said → first word, the worker answering with `talk.say` | 28, 36 and 71 s |
| Said → first word, the speaker on the same server | in real runs, beside its own worker: middle 7.4 s (3.1 to 21, 22 times). Asked alone: middle 4.6 s (90 times). At the server's quietest: 0.2 to 0.3 s |
| Are corrections obeyed? | Yes: all three (capitals, leave a file out, another name for the index) in each of the four runs that finished, and the summary already written was done again. A fifth run broke off before its end: Glimmer's answer could not be read four times |
| Does the speaker send words the right way? | Glimmer: 10 of 10 changes passed on, 10 of 10 stops stopped, 0 of 10 "don't stop" taken for a stop. Apple's own model: 2 of 10 and 2 of 10; most of what it said was empty |
| Wrong statements by the speaker | Glimmer, judged by hand. In real runs 1 of 12: "three of five notes are done", when one was; it had counted actions. On moments kept from runs 1 of 90, and 2 that left out a failure because the facts did. The facts now keep failures and give no count: "how many are done?" went from 5 to 7 right of 8. Counting stays its weak side; a plan's checklist would give it the number |
| How much a speaker slows the worker | The same 353 tokens, best of 8: alone 10.4 s, a question every 5 s 15.9 s, one after another 16.4 s. The middle times (22, 24, 21 s) show no difference: the other users weigh more |
| "That's enough, stop there" → stopped | 3.6 s through the speaker (one run). A Stop button needs no model |
| Tests | 14, with scripted models; the same ones natively and as wasm |

Two things the runs taught. **A weak speaker is dangerous if its "answer" takes words away**: Apple's model called 8 of 10
corrections a question. So an answered message is still read by the worker, and with that rule three corrections it
misjudged were all obeyed, and in the run with six questions the worker did not answer any again. And **the worker itself can
be wrong**: Glimmer at times writes calls in a form of its own (`<atem:invoke …>`), which the engine hands to the tool as if it
were the input. In one run three of five files were never
written, and the reply said all were. A speaker can only repeat that. It is worth mending in `response.rs` before anything here.

**Voice, with 18 sound files** (three voices of `say`, no microphone, nothing played):

| Part | Time |
|---|---|
| A pause of 0.3 s found, and the text settled | 0.31 to 0.43 s |
| The model's first word, on the busy server | 1.1 to 11.7 s |
| The first sound of the voice, once warm | 0.01 to 0.11 s |
| **End of speech → first sound** | **middle 5.7 s (2.5 to 12.5)**; everything but the server's queue is about 0.5 s |
| Speaking over it → silence | 0.04 to 0.11 s, by how many loud moments are asked for |

A pause alone is a poor end of turn: at 0.3 s it cut in on 7 of 18 (6 of them have a pause for thought), at 0.7 s on 3, at
1 s on none. Its own voice coming back at −20 dB would have interrupted it: without echo cancelling, headphones only.

## 4. Voice: three ways

A **cascade** puts an ear before sections 1 and 2 and a voice after them: speech to text, the end of the turn, the
speaker, text to speech. **Real full duplex** is one model that takes in and gives out sound at once, deciding every
80 ms whether to speak or be silent. The newest have come to the shape of section 1: a model that talks, and behind it an
ordinary agent that works (AmphionLive, December 2026; Duopra, November 2026).

| Models that listen and speak at once | Licence of the weights | On this Mac | End of turn to answer, cuts in too early¹ |
|---|---|---|---|
| **AmphionLive-1.0** 9B / 4B / 1.7B (Nov 2026), hands work to an agent | Apache-2.0; its ear OpenMDW-1.1 | its own MLX 4-bit: 10.7 / 7.9 / 6.5 GB | 1.00 s, 4% |
| **NemotronLabs VoiceChat** 11B (Aug 2026), calls tools; English | OpenMDW-1.1 | community MLX 4-bit: 9.2 GB | 0.85 s, 18% |
| **PersonaPlex** 7B (Jan 2026), no tools | NVIDIA Open Model | community MLX 4-bit: 5.8 GB, marked non-commercial; 0.87–0.94 of real time on an M2 Max | 0.68 s, 18% |
| **Moshi** 7B (Sep 2024), no tools | CC-BY 4.0 | Kyutai's MLX 4-bit: 5.2 GB | 0.44 s, 85% |

¹ All four measured by AmphionLive's authors on data-centre GPUs: one source, and not a neutral one. None was run here.
In a browser there is only PersonaPlex, as a WebGPU build of 3.8 GB.

**What a Mac has by itself** (tried here, macOS 27.3). `SpeechAnalyzer` writes speech down on the device; on files it
asked for no permission. Words come about once a second, but told to settle at a pause it has them all, usually within
0.05 s. It has only a Swift interface, so Rust needs a small Swift library beside it. The older `SFSpeechRecognizer` **may
send sound to Apple** unless `requiresOnDeviceRecognition` is set. `AVSpeechSynthesizer` gives its sound as buffers, so it can
be cut at any sample. `setVoiceProcessingEnabled` takes what is played out of what is heard; it needs a real device, so it is
**not tested**.

**What a browser has by itself** (Chrome 159, asked here, and MDN).

| | Stays on the device? |
|---|---|
| `SpeechRecognition` as it comes | **No: the browser may send the sound to a server, and Chrome does.** Safari has no way to forbid it |
| `SpeechRecognition` with `processLocally = true` | Yes. Chrome 139, Firefox 160; Edge only behind a flag in its test versions. The language is downloaded first; here Chrome said `downloadable` |
| `speechSynthesis` with a voice whose `localService` is true | Yes. The page gets no sound, only "speak" and "cancel" |
| `speechSynthesis` with another voice | **No: the text goes to a server.** Chrome here lists 19 such "Google …" voices among 202 |
| `getUserMedia` with `echoCancellation` | Yes. Chrome cancels what it plays itself; whether that covers `speechSynthesis` was not found out |

So a page must set `processLocally`, pick only local voices, and say "typing only" where it can do neither.

**Threads in a page on GitHub Pages.** It cannot send the two headers (COOP, COEP) that shared memory needs; people have asked
since March 2022. So no `SharedArrayBuffer` and no wasm threads (seen here: `crossOriginIsolated` false). A service worker can
add the headers, with a reload and mixed reports; not worth it here. What works without: **async tasks**, which is all this
design needs, as the model is elsewhere; **Web Workers**, each with its own copy of the wasm, handing sound over by message
(20 ms of it there and back: under 1 ms here); **AudioWorklet**, the browser's own sound thread, for finding pauses. A speech
model in the page would have one core, or WebGPU.

## 5. The path

Each step is useful if nothing after it is ever built.

1. **The inbox** (`tools: …, talk`). Words are never dropped again; the reply waits for what is unread; a stop holds
   between the calls of one answer. With it, the status line and the worker's own sentence. A model call is added only when
   you speak during a step.
2. **Answers read as they are written.** It is wanted anyway (`agent-gaps.md`, row 4). It also frees the server: today, on a
   computer, Stop lets go of the answer and the server goes on writing it.
3. **The speaker**, by a line of metadata: `speaker: {model}`, one new key in the agent's file. No line, no speaker, and
   nothing else changes.
4. **A voice out**, local voices only: the reply and what the speaker says. One button, and speaking stops it.
5. **An ear**, on the device only. A pause of 0.3 s starts the speaker; its first sound waits until 0.7 s, and is dropped if
   the person goes on. Then echo cancelling, tried with a person in the room.
6. **Try one full-duplex model** in the place of ear, speaker and voice: AmphionLive 9B or 4B. Its `delegate` is our inbox.

**What would change my mind.**
- *Step 3:* if workers' steps are short (under about 2 s), `talk.say` answers a question soon enough, and the speaker can go.
- *Steps 4–6:* if AmphionLive runs in real time on this Mac beside the worker, take it before building step 5: the ear,
  the end of the turn and the echo are the hard parts, and it has learned them.
- *One server:* if the first word of the speaker takes over 1 s most of the time, it needs a server of its own, or goes.
  Tonight, on a shared one, it did.
- *The whole:* if a person who has step 1 for two weeks never writes during work, stop there.

## 6. What to try, not downloaded

| For | Model | Size | Licence |
|---|---|---|---|
| Is the turn over? | Smart Turn v3.2 (also runs in a page) | 9 MB | BSD-2 |
| Is it speech, or a door? | Silero VAD | 2 MB | MIT |
| Speech to text in a page | Moonshine streaming tiny / small | 180 / 560 MB, less when quantised | MIT |
| A better voice, in a page too | Kokoro 82M | 163 MB (fp16) | Apache-2.0 |
| All of it at once | AmphionLive-1.0 4B, then 9B, MLX 4-bit | 7.9 / 10.7 GB | Apache-2.0, its ear OpenMDW-1.1 |

## Sources

Read on 2026-12-22 and 23. Sizes and licences are from each model's page on Hugging Face.

- Full duplex: [AmphionLive paper, 2026-12-08](https://arxiv.org/abs/2612.13684) and [code](https://github.com/AmphionTeam/AmphionLive);
  [Duopra, 2026-11-19](https://arxiv.org/abs/2611.25773); [frontend and backend for tool calls, 2026-09-16](https://arxiv.org/abs/2609.19334);
  [NemotronLabs VoiceChat, 2026-08-03](https://huggingface.co/nvidia/NVIDIA-NemotronLabs-VoiceChat-11B); [PersonaPlex](https://github.com/NVIDIA/personaplex);
  [Moshi](https://github.com/kyutai-labs/moshi); [speech-swift, speeds on Apple silicon](https://github.com/soniqo/speech-swift);
  [PersonaPlex for WebGPU, 2026-03-17](https://huggingface.co/idle-intelligence/personaplex-24L-q4_k-webgpu)
- Interruption: [OpenAI, Realtime conversations](https://developers.openai.com/api/docs/guides/realtime-conversations)
- Apple: [WWDC25 session 277](https://developer.apple.com/videos/play/wwdc2025/277/), and the macOS 27.3 SDK's own files:
  `Speech.swiftinterface`, `SFSpeechRecognitionRequest.h`, `AVAudioIONode.h`, `AVSpeechSynthesis.h`
- Browsers: [SpeechRecognition](https://developer.mozilla.org/en-US/docs/Web/API/SpeechRecognition),
  [processLocally](https://developer.mozilla.org/en-US/docs/Web/API/SpeechRecognition/processLocally) and [its versions](https://github.com/mdn/browser-compat-data/blob/main/api/SpeechRecognition.json);
  [Chromium's own client, which sends sound to google.com](https://chromium.googlesource.com/chromium/src/+/cf18f7682d2002fc2b86276b73c143a39ba049e5/chrome/services/speech/cloud_speech_recognition_client.cc);
  [Edge, 2026-11-23](https://learn.microsoft.com/en-us/microsoft-edge/web-platform/speech-recognition-api);
  [Chrome's intent to ship, 2025-01-06](https://groups.google.com/a/chromium.org/g/blink-dev/c/VNOok2dbmHM);
  [localService](https://developer.mozilla.org/en-US/docs/Web/API/SpeechSynthesisVoice/localService);
  [echoCancellation](https://developer.mozilla.org/en-US/docs/Web/API/MediaTrackConstraints/echoCancellation) and [Chrome's cancellers](https://developer.chrome.com/blog/more-native-echo-cancellation/)
- Threads: [GitHub Pages and the two headers](https://github.com/orgs/community/discussions/13309); [crossOriginIsolated](https://developer.mozilla.org/en-US/docs/Web/API/Window/crossOriginIsolated);
  [coi-serviceworker](https://github.com/gzuidhof/coi-serviceworker); [AudioWorklet](https://developer.mozilla.org/en-US/docs/Web/API/AudioWorklet)
- Turn end: [Smart Turn](https://github.com/pipecat-ai/smart-turn)
