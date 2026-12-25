# Models inside the app: how they are kept, run and swapped

2026-12-23. A plan, and since the same day **steps 1 and 3 to 6 are done, for a Mac**. What step 1 found with the
real files is marked **[S1]** here, and all of it is in [experiments/models](../experiments/models/README.md). It
builds on [places-and-senses.md](places-and-senses.md).

**What is built, and where it differs from the plan below**

| | |
|---|---|
| **The standard** | `models/{name}/model.md`, checked by the build. A person's own is `state/models/{name}.md`, one file beside the endpoint files, not a folder |
| **Settings are data** | `## parameter` in the same file: a key, a name, a line of help, a kind (`number` with its bounds and step, `one-of`, `switch`, `voice`, `words`), a default, a unit. The page draws the control, the tool checks the value, a server is sent it by its key |
| **The page** | Models, in the menu ([models-page.md](models-page.md)). No model and no setting is named in its code |
| **The tools** | `set_voice` and `change_model` were extended; no new one. Both are the person's alone, so no model picks who hears, or fetches |
| **Fetching** | `ureq` and `ring`; goes on after a cut, checks size and SHA-256, five redirects at most, `https://` only |
| **Whisper, Kokoro** | [crates/speech](../crates/speech/src/lib.rs) on RTen, each on a thread of its own, let go after 2 minutes |
| **Speed** | the voice's own is 1; above 1.6 it is made at 2; the sound is then stretched, at the same pitch. Whisper hears every English word back up to 1.5 times. In Spanish at 1.75 and 2 it misses two or three of twelve |
| **Servers** | `api: transcriptions` and `api: speech`, on a Mac. On another machine `https://` only. A yes to sound going there is kept as the address. Tried with a small server of the tests, with no real one |
| **Plugs** | a program of the person's own that listens or speaks, while it is said or made, with settings the app does not know: [plugs.md](plugs.md) |
| **Thinking** | an endpoint file can be picked for the chat. A program too, on a computer ([models-page.md](models-page.md)). One that is a line for a shell, or speaks the `responses` API, is shown with why the chat cannot use it |
| **The wake word** | stays with this device, whoever is picked, and so do its questions: whether it can, and whether sound leaves |

**Not built:** anything in a page (step 2 and the page half of 4 to 7); a microphone and a loudspeaker on Linux, Windows
and the iPhone, so no model there; letting go when memory is short, and a word before a fetch that a model is large for
the device; the marks of which word is said; the smaller Kokoro. **Not tried:** a person speaking into the microphone of
the real app with Whisper, since that needs the person's yes to macOS; and how Kokoro sounds to a person.

**The answer in short**

- **One runtime: RTen.** It is written in Rust, uses no C, and its own examples run both Whisper and Kokoro. It adds
  about 3 MB to a computer's app; with the words turned into signs for Kokoro, in English and Spanish, 7.9 MB [S1]. In a
  page it is a file of its own, 0.65 MB packed, 2.9 with those signs [S1], fetched only when needed.
- **It uses the processor, not the graphics chip.** That is enough for Whisper everywhere we could measure, and for
  Kokoro on a computer. In a page on one thread, Kokoro is a little slower than speech (0.8×, or 1.0× with instructions
  not every browser has [S1]), on a very fast Mac. With eight
  threads it is 4.7 times as fast. GitHub Pages does not allow threads by itself; a small service worker of ours can.
- **The second road** is ONNX Runtime. In a page, for its graphics chip: 15 times faster than speech, for 7 MB more
  (packed) of C++. On a computer or phone, as sherpa-onnx, which has the code around both models. Both read the same
  kind of file, so taking one later keeps most of a package.
- **A model is a folder with a `model.md`**, like a theme. One line in the preferences picks one for each role. The
  system's own voice and a server you already run are entries of the same list.
- **The weights are never inside the program.** They are fetched when you say yes, checked, and kept.

How to read the numbers. **[M]** was measured for this plan on 2026-12-23, on an M4 Max that three other builders were
using, so repeat runs differ and one was four times slower. No weights were downloaded: the models had the true shape
and **random weights**. That says how fast it is and whether it runs, and **nothing about how good the words or the
voice are**. **[S1]** was measured in step 1 with the real files, on the same Mac, as busy. Every other number has its
source in section 9.

## 1. Which runtime

| Runtime | Whisper | Kokoro | Where | Graphics chip | C | Adds | Licence, upkeep |
|---|---|---|---|---|---|---|---|
| **RTen** 0.28 | yes, its example [1] | yes, its example [1]; runs here [M] | Mac, Linux, page tested by its makers [1]; built for iPhone here [M]; Windows, Android not tried | no | no | 2.9 MB; page 2.7 MB, 0.8 packed [M] | MIT/Apache; 100+ changes in 3 months, **nearly all by one person** [2] |
| **ONNX Runtime** 1.31 | yes | yes | all of them; Rust through `ort` (still a release candidate) [3] | Core ML, WebGPU, DirectML | **C++** | ready-made part 10 to 13 MB packed, Windows 32 [4]; page 14.8 MB, with GPU 28.7 (3.8 and 7.1 packed) [M] | MIT; Microsoft |
| **candle** 0.11 | yes | no: offered and closed unmerged, April [5]; the crate `any-tts` has it | Mac, Linux, Windows; page | Mac, NVIDIA; **none in a page** [6] | no | 1.2 MB, encoder only [M] | MIT/Apache; 23 changes in 3 months [2] |
| **burn** 0.22 | English only, by the crate `speech-to-text` [7] | yes, by `burn-onnx`, but its sound is **not right yet** [26] | all, by its papers | yes, in a page too | no | page 48 MB, 6.3 packed, before shrinking [M] | MIT/Apache; very active, changes often |
| **tract** 0.23 | encoder runs [M] | **no**: stops at `TopK` [M]; asked since 2025 [8] | Mac, Linux, Windows, phones, page | Mac only | no | 17 MB [M] | MIT/Apache; active |
| **whisper.cpp** 1.9 | yes, the best known | no | all; its page example needs threads [9] | most | **C++** | not measured | MIT; very active. Its Rust side `whisper-rs` moved to Codeberg, last release March 2026 [27] |
| **sherpa-onnx** 2.0 | yes | yes; Spanish only with phonemes from us [28] | Mac, iOS, Android, Linux, Windows through its own Rust crate; page by a build of its own [28] | through ONNX Runtime | **C++**, on ONNX Runtime | ready-made part, packed: Mac 23 MB to link in or 10 beside the app, iPhone 9 to 34 [28] | Apache-2.0; very active, mostly one person [28] |
| **kjarni** 0.9 (new) | yes, small and larger | yes, English only | Linux, Windows, Mac, page; no phone named [10] | yes, in a page too | no | page 9.8 MB [10] | MIT/Apache; begun Aug 2025, one main author, a large library |
| **wavo** 0.10 (new) | yes, multilingual | no | Mac, Linux, Windows; no page [11] | yes | no | not measured | MIT; one author |
| **Core ML** | yes [12] | yes [13] | **Apple only** | and the Neural Engine | system's | small, but other files and Swift | MIT, Apache |

**Threads in a page** need two headers (COOP, COEP), and GitHub Pages does not let you send them. There are two ways:

- **Without them:** one thread for each *worker*. Two workers, each with its own copy, ran side by side at full speed
  [M]. One can say a sentence while the other makes the next.
- **A service worker adds them**, at the price of one reload on the first visit [29]. Tried here with a plain server
  that sends no such header, in Chrome: after one reload the page had threads, and RTen used them **unchanged** [M].

[full-duplex.md](full-duplex.md) calls the second way not worth it. That was right there, where the model is elsewhere.
Here it makes Kokoro six times faster, and step 7 needs a service worker anyway. What it costs:

- **The build uses compiler features that are not stable.** The standard library is built again with `atomics`, and the
  compiler warns that this switch will change. So it is a second file for the worker alone (3.4 MB, 1.0 packed),
  never the app's own page.
- **Everything the page loads from another site must allow it.** Hugging Face's answers do by the rules; not tried.
- **Safari and Firefox were not tried**, nor our own page.

Speed [M]. Kokoro made 3.75 s of sound; more than 1× means faster than speech.

| | Whisper base, 30 s heard | then, for each word piece | Kokoro |
|---|---|---|---|
| RTen, Mac, 8 threads | 0.13 s | 19 ms | 0.48 to 0.80 s (5 to 8×) |
| RTen, Mac, 1 thread | 0.9 s | 20 ms | 2.5 s (1.5×) |
| RTen, in a page | 1.7 s | 19 ms | 3.9 s (**1.0×**) |
| RTen, in a page, that build, 1 thread | 2.0 s | – | 4.7 s (0.8×) |
| the same, 4 threads | 0.51 s | – | 1.3 s (2.9×) |
| the same, **8 threads** | **0.28 s** | – | **0.79 s (4.7×)** |
| ONNX Runtime, in a page, no GPU | – | – | 4.7 s (0.8×) |
| ONNX Runtime, in a page, **GPU** | **0.023 s** | – | **0.25 s (15×)**; the first time 1.8 s |

With the real files [S1], built as an app has to build it (see below):

| | Whisper base at 8 bit, 30 s heard | then, for each word piece | Kokoro, 3.3 to 4.4 s of sound |
|---|---|---|---|
| RTen, Mac, 12 threads | 0.09 s | 6 ms | 6 to 10× |
| RTen, Mac, 1 thread | 0.5 s | 5 to 10 ms | 1.5 to 1.7× |
| RTen, in a page, 1 thread | 1.9 s | – | **0.8×** |
| the same with `relaxed-simd` | 1.7 s | – | 0.8 to 1.0× |

12 s of dictation were words 0.4 s after the end on the Mac and 2.5 s in a page. **A trap:** our release is built for size
(`opt-level = "s"`), and that makes RTen four to five times slower. Its own crates have to be built for speed
(`[profile.release.package.rten-gemm]` and six more), for 0.45 MB.

By the random weights, ten seconds of dictation are words about 2.4 s after you stop, in a page on this
Mac (1.7 s, and some 35 pieces),
on one thread. The pieces were not timed on more.

**Why not the others.** candle has no Kokoro and no graphics chip in a page. (It does build for a page with fast
instructions: 0.11.1 did here [M], though the issue about it is still open [14].)

burn is the nearest other road in Rust alone, and it has the graphics chip in a page. `burn-onnx` turns an ONNX file
into Rust, and Kokoro is one of its own checks. Two things speak against it today. Its sound does not match ONNX
Runtime's: the likeness is 0.75 where 1 is the same, and it fails its makers' strict test [26]. And the calculation is
fixed when the app is built, so a new model is a new version of the app, not only a new file.

**sherpa-onnx** is the best known library that runs both models, and since version 2.0 it holds no GPL code. It is the
strongest second road **outside a page**: the mel, the decoding, the voices and the word list are written already. It is
not the first, for four reasons. It is C++ over ONNX Runtime, and heavier than RTen. Its build script fetches the
ready-made part from GitHub and checks no hash. A word that is not in its list is **skipped**. And Spanish would still
need our own phonemes, which it does accept. So it would save us least where we have most to write.

kjarni is the one to watch: Rust, both models, a graphics chip in a
page. It is young, wide, and brings much we do not need. Look again in three months. Core ML is by far the fastest on
an iPhone (3 s of speech in 0.06 s [13]) but is a second set of files for one maker's devices. It is a later
`runs:` value, not the base.

**Two cautions about ONNX Runtime.** `ort-web`, the Rust bridge for pages, reports each use to its makers unless told
not to (`with_telemetry: true` is in its source [15]). We would call Microsoft's own files from a few lines of
JavaScript instead. And its Mac build for Python carries telemetry too [16]; ask that of any ready-made part first.

## 2. What is in a package

```text
  sound ─► 16,000 samples a second ─► mel (a picture of the sound) ─► encoder ─► decoder ─► pieces ─► words
           └──────── our code ───────┘                                └─ Whisper ─┘         └ vocab.json ┘

  words ─► numbers, signs written out ─► phonemes ─► ids ─► Kokoro ─► 24,000 samples a second ─► loudspeaker
           └──────────── our code and a dictionary ───────┘    ▲
                                                             a voice (0.5 MB)
```

- **Whisper:** two graphs (encoder, decoder) and `vocab.json`. The mel filters are a formula: code, not a file. No
  tokenizer library is needed, because we only turn ids into words, never words into ids. `vocab.json` ends at 50257: the
  ids of the languages and of "write it down" come after, and are ours to write in code [S1].
- **Kokoro:** one graph, a table of about 115 phoneme signs, and one file for each voice (510 × 256 numbers). There
  are 54 voices, three of them Spanish. Their makers give the Spanish ones no grade [17]. The file we have also gives how
  long each sign lasts, and takes **only a whole number as its speed** (1 or 2). The graph makes noise of its own, so
  RTen needs its feature `random` [S1].

| File format | Holds | For us |
|---|---|---|
| safetensors | numbers only | the model must be written in Rust, once for each kind |
| GGUF | numbers in small forms, and notes | the same; smallest files; the world of whisper.cpp |
| **ONNX** | numbers **and the calculation** | a new model of a known kind is only a new file. Both roads read it. **Chosen** |

Sizes in MB (10⁶ bytes), read from the hosts today [18]:

| | full (f32) | half (f16) | 8 bit | smaller |
|---|---|---|---|---|
| Whisper tiny, ONNX | 151 | 76 | 41 | GGML 32 |
| **Whisper base**, ONNX | 291 | 146 | **77** | GGML 60 |
| Whisper small, ONNX | 968 | 485 | 249 | GGML 190 |
| Whisper large-v3-turbo, ONNX | 3,236 | 1,618 | 1,085 | GGML 574 |
| **Kokoro**, ONNX | 326 | **163** | 92 | 86 |

- The small ONNX files of Kokoro lean on habits of ONNX Runtime. RTen's author says not to use them, and offers one
  of 341 MB that works [1]. Our own export at half size (163 MB) ran in RTen; at 8 bit it did not [M].
- 4 bit makes Whisper base *larger* in ONNX (142 MB): its word table stays whole.

**Memory** [M]: Whisper base's encoder 197 MB on the Mac; in a page 239 MB, at 8 bit 126 MB. Kokoro 821 MB at its peak on
the Mac, 660 MB in a page. With the real files [S1]: Whisper base at 8 bit 595 MB on the Mac and 478 in a page (its
decoder writes the 8-bit tables out in full); Kokoro 1,070 MB and 682. On a computer RTen can map the file instead of
reading it (its feature `mmap`): then 497 and 727 MB. This, not the download, is what rules out old phones.

**Other devices**, measured by others: Kokoro on an i7-14700F with 4 threads, 10× [19]. Whisper *small* on a weak
N100, two cores: 30 s heard in 18 s [11]. **For RTen on a phone, or a page on a phone, nobody has a number.** Step 2 gets one.

**Words to phonemes, without the GPL.** espeak-ng is GPL-3.0: linking it would put the whole app under the GPL.

| | English | Spanish | Weighs | Licence |
|---|---|---|---|---|
| `misaki-rs`, dictionary only | what Kokoro was trained on; an unknown word is **not said** | – | 11.8 MB [M] | MIT |
| `loqui-g2p` | the same, and a small network guesses unknown words | – | 12.2 MB [M] | MIT |
| `uccharan` | yes: joins misaki's **gold** dictionary alone, picks the reading of "read", says numbers and money; drops "5:30" [S1] | **yes, in the signs Kokoro learned from**, numbers too: 0.54% of sounds differ from espeak-ng's by its author's test [30]; 20 sentences tried: every sign is in Kokoro's table [M] | Spanish in a page 2.4 MB, 0.8 packed [M]; on the Mac 3.4 MB, English 0.2 [S1] | Apache-2.0 |
| `tinyg2p` | good, but writes stress and weak vowels another way: 58% of 5,045 words the same without those [M] | **yes**, wrong in 1 of 100 words by its author's test [20]; one sentence tried: every sound is in Kokoro's table [M] | 1.6 MB [M], Spanish 17 kB [20] | MIT |

- **Spanish: try `uccharan` first**, `tinyg2p` second; step 6 lets a Spanish speaker choose. uccharan copies espeak-ng's
  reading on purpose, mistakes too ("pingüino" gets a syllable too many), because the voices learned that. In the same
  sentences tinyg2p left the numbers as digits, which Kokoro cannot say, so we would write that part. Whisper
  heard both back equally well: 2 of 52 words wrong [S1]. With tinyg2p alone the app would be 3.4 MB smaller.
- **Two cautions about uccharan.** It is new (November 2026, 5 stars, one author). And its Spanish rules are written by
  hand, but were tuned against espeak-ng's output, and a few number readings come from running it [30]. No code or
  dictionary of espeak-ng is in it. That is less than the silver dictionary below, but the same kind of doubt. Some of
  its other languages are tables made by espeak-ng: do not turn those on.
- **English:** take misaki's **gold** dictionary (3.0 MB, 0.7 packed) as a file of the package,
  with `tinyg2p` for the words it lacks. The joining (signs, numbers, which reading of "read") `uccharan` does, for
  0.2 MB; ours are the times of day and moving tinyg2p's stress mark to the vowel [S1].
- **Leave out misaki's silver dictionary.** Its author made it by running espeak-ng [21]. Whether the GPL reaches the
  output of a program is a lawyer's question; without it we need no answer. `loqui-g2p` carries it, and its network
  learned from "the misaki lexicons", so it has the same doubt.
- Whichever is taken, a person who speaks Spanish has to listen before it is offered.

## 3. One standard: `models/{name}/model.md`

It is read as a theme is. The shipped files are compiled in and checked strictly by the build. Yours are in
`state/models/{name}/model.md`, checked when saved; a mistake is refused with every reason. The form is the one of
today's `models/local.md`: first what it is, then `## section`, `- key: value`. A section may be repeated, which the
app's Markdown reader already allows.

```markdown
Hears about a hundred languages, English and Spanish among them. It can write words nobody said when it hears silence.

## model
- role: listen
- runs: here
- format: onnx
- shape: whisper
- languages: en, es, fr, de, it, pt
- licence: Apache-2.0
- memory: 600 MB
- gpu: no
- from: https://huggingface.co/onnx-community/whisper-base/resolve/27a07b4b52b3a4c5886134bb4320e93e1a4bbc7c/

## file
- part: encoder
- path: onnx/encoder_model_int8.onnx
- size: 23201297
- sha256: ca6177401f86a2c6b4dc5f7fc02fbca680678906bd0c22f6d89f0b80f124253f

## file
- part: decoder
- path: onnx/decoder_model_merged_int8.onnx
- size: 53693315
- sha256: fa3ef9902734ce5ae6f9ef2bdb2ba9a6c4b5785b09f4f420ce036573dc9d090b

## file
- part: words
- path: vocab.json
- size: 1036584
- sha256: 50d6a919f0a0601d56a04eb583c780d18553aa388254ba3158eb6a00f13e2c1a
```

```markdown
Reads aloud, in English and Spanish.

## model
- role: speak
- runs: here
- format: onnx
- shape: kokoro
- languages: en, es
- licence: Apache-2.0
- memory: 1100 MB
- gpu: helps
- from: https://huggingface.co/robertknight/kokoro-onnx/resolve/09b93dc3dfafca047deddfe940c752178ac9fbd0/

## file
- part: voice-maker
- path: kokoro.onnx
- size: 340639505
- sha256: 763aa65b6eb5b1d54890a778d269fd03791e95cafe52f02ff5b905e814d2f375

## file
- part: voice
- name: Heart
- language: en-US
- from: https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/1939ad2a8e416c0acfeecc08a694d14ef25f2231/
- path: voices/af_heart.bin
- size: 522240
- sha256: d583ccff3cdca2f7fae535cb998ac07e9fcb90f09737b9a41fa2734ec44a8f0b

## file
- part: voice
- name: Dora
- language: es-ES
- from: https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/1939ad2a8e416c0acfeecc08a694d14ef25f2231/
- path: voices/ef_dora.bin
- size: 522240
- sha256: f66ec66bd295acb18372e37008533a9a3228483ccd294e7538d5d9294ac9a532

## file
- part: phonemes
- language: en
- licence: Apache-2.0
- from: https://raw.githubusercontent.com/hexgrad/misaki/fba1236595f2d2bf21d414ba6e57d25256afada3/
- path: misaki/data/us_gold.json
- size: 3000469
- sha256: dc414872a49a28ae6c141463d502fd945f3b2fde040484fdc47d00cc4612686f
```

These sizes and hashes are real, and each address names one exact version, so it cannot change under us. `memory` is
what the Mac needed at its highest [S1]; a page needs less. The build also refuses a file with no hash, an address that is not
`https://`, and a licence that is not on a short list.

**The pointer**, in the preferences beside `theme`:

```markdown
## models
- listen: system
- speak: kokoro
- think: local
```

**The same list, whatever runs it.** `runs:` says who does the work:

| `runs:` | Example | Files | Its first state |
|---|---|---|---|
| `system` | `system`: the Mac's recogniser and voices, or the browser's | none | loaded |
| `here` | `whisper-base`, `kokoro` | yes | known |
| `server` | `local`: an address, with `api: chat`, `transcriptions` or `speech` | none | loaded, if it answers |
| `command` | a program such as `claude -p` | none | loaded |

- Today's `models/local.md` is this already, for the role `think`. It stays valid: with no `role:` it is `think`.
- `shape:` names a piece of our Rust (`whisper`, `kokoro`), as `body: cat` does in a pet. **A new model of a known shape
  is only a file. A new shape is new code**, about 300 to 600 lines. No format can avoid that.
- `system` stays the pick until you choose another, so nothing is ever fetched by itself.

## 4. The life of a model

```text
           you want it        you say yes            all in, the hash is right
   known ─────────────► asked ────────────► fetching ─────────────► kept ◄──────────────┐
     ▲                    │ no                │   ▲                   │ first use,       │ 2 minutes idle,
     ├────────────────────┘               cut ▼   │ go on             ▼ or picked        │ or memory is short:
     │                                      halted               loading ──► loaded ────┘ unloaded
     │                                                                │        │  ▲
     │                                          cannot be read,       │  start ▼  │ done
     │                                          or no memory: kept,   ▼       working
     │                                          and it says why ◄─────┘
     └── removed, from halted or kept: by you, or the browser cleared it
```

| Step | Who starts it | If it fails |
|---|---|---|
| **asked** | you: picking a model that is not here shows its size, licence and host | No: the pick stays as it was |
| **fetching** | the app, after your yes | It goes on from the last byte. A server that ignores the wish for a part: from the start. Not enough room is said *before* the first byte |
| **checked** | the app, while it writes: size and SHA-256 | the file is thrown away and fetched once more, then it stops and names the file |
| **kept** | – | files are named by their hash, so two models share a voice and none is stored twice |
| **loading** | the first use, or your pick; never the app's start | back to *kept*, with the reason; the old model goes on |
| **idle, unloaded** | the app: after 2 minutes, or a memory warning | – |
| **removed** | you | refused while it works, or while another needs the same file: then only what is free goes |

**A swap while it works.** The rule is a theme's: one pointer moves. Behind it is a slot with two places:

```text
   slot "speak":   now: the Mac's voice ──says its sentence to the end──► let go
                   next: kokoro ──loading──► loaded ──► becomes "now" at the next sentence
```

- **Speaking:** the sentence ends in the old voice, the next is in the new one. **Listening:** the old one keeps this
  dictation to its end; the next press of the microphone uses the new one. Words in the box are never touched.
- If the next one cannot load, `now` stays, the pointer goes back, and a sentence says why.
- If both do not fit in memory, the old one is let go first. There is a short silence, and the page says "loading".

**Memory.** Dictating already silences speaking, so the two never work at once. On a small device only one is loaded at
a time; on a computer both may be. A model that needs more than half of what the device has is not refused, but the
page says so before you fetch. A browser tells little about memory, so there the only honest test is to try.

**Unloading in a page means ending its worker.** A page's wasm memory grows but never shrinks. The worker also keeps
the page smooth, since the calculation holds its thread. And it is how Stop works at once: end it, start another.

**Where the files are.** On a computer `state/models/kept/{sha256}`, not in the store, whose documents are small. In a
page in OPFS, the browser's private files, written in pieces by the worker (today's `opfs.rs` writes a file whole):

- How much fits: Chrome and Safari up to 60% of the disk; Firefox 10% or 10 GB, whichever is less. When the disk
  fills, the browser clears the sites used least. **Safari also clears a site not touched for seven days of use** [22].
- So the app asks the browser to keep it (`persist()`), looks at each start whether the files are there, and shows a
  cleared model as *known* again, never as an error.

## 5. The hosted version: small, or all of it

| | **Small** (every visitor) | **All of it** (one button: "Keep everything here") |
|---|---|---|
| First load | the page as now: 23.3 MB [18], sent packed as about 9 | the same |
| Voice at once | the browser's own | the same, until the rest is in |
| Then | the voice worker, 0.8 MB packed, when a `here` model is first picked; then that model's files | the worker, Whisper base (78 MB) and Kokoro (344 MB, or 167 with our own export) |
| Together | 9 MB, and what you pick | about 430 MB, or 255 |
| Without a network | not today | yes, once step 7 is built |

It is **one site**, not two builds: the second is the first with a list fetched ahead. A `model.md` weighs 1 to 2 kB, so
every model is in the list from the first second.

**From where.** Asked today with another site's `Origin`, and for 100 bytes of a file:

| Host | May any page read it? | Parts of a file? | Use |
|---|---|---|---|
| **huggingface.co**, and the server it sends you to | yes | yes (206) | **weights.** 3,000 files each 5 minutes for one asker, said by its own headers |
| raw.githubusercontent.com | yes | yes (206) | the small dictionary |
| cdn.jsdelivr.net | yes | **no**, it sent the whole file | ONNX Runtime, if we take the second road |
| our GitHub Pages | yes | yes today (206), also for the big file; [restart.md](restart.md) had found it unreliable | the page and the worker |
| **GitHub releases** | **no** | yes | not for a page |

- **Weights do not go on Pages.** A site may have 1 GB and should send 100 GB a month [23]: that is about 230 people
  taking all of it. Our own list of files also stops at 40 MiB.
- What the person's browser tells Hugging Face: its address, and which model. The question before the fetch says so.
- **Offline** needs a service worker that keeps the page itself; there is none today. Without it the models are still
  there, but the page does not open.
- **The computer's app** has the same two options. The download stays as it is. An "all of it" package has the weights
  as files beside the program, never compiled in: else every new version of the app would carry them again.

## 6. What `Listener` and `Speaker` need

`dev/voice` has them nearly right: no system's type, and the page only asks. A model shows one thing they hide: the
system's listener *is* its microphone. A model only turns samples into words. So under the abstracts are two smaller
ones each, and one adapter:

```text
   the page ─► Listener ─┬─ the system's (microphone and recogniser in one)
                         └─ OfModel ─ Microphone (samples) ─► Hears (samples → words)     whisper · a server
   the page ─► Speaker ──┬─ the system's
                         └─ OfModel ─ Says (words → samples, word times) ─► Loudspeaker    kokoro · a server
```

`Microphone` and `Loudspeaker` are picked in `host.rs`, once for each system. `Hears` and `Says` are the same Rust
everywhere. The changes to the two traits, small if made now:

| Change | Why |
|---|---|
| `Can` also says `NotFetched { bytes }` and `Loading { part }` | the button can say "Fetch, 78 MB" and show how far it is |
| `Why` also says: no room, memory is short, the file was damaged, no network | each is a sentence in `en.md` and `es.md` |
| `host::listener()` becomes `host::system_listener()`; a new `models::listener(picked)` gives the picked one | the pointer decides, and `host.rs` stays the only place that knows the system |
| `heard()` may give words late, and `Ended` comes only after the last | Whisper answers after the phrase, not during it |
| `voices()` gives the picked model's voices; a saved voice the new model lacks falls back to the language's own | a swap must not leave a name that nobody knows |
| `Said::At` may be missing | the Kokoro we have gives its durations, so it can tell when each word is said [S1]; others may not |
| the speed may be one the voice cannot do | our Kokoro file takes 1 or 2 and nothing between [S1]: another export, or the sound stretched afterwards |

What the page will *feel*, even with no change in it: with the system's recogniser words appear as you speak. Whisper
works on finished pieces, so ours shows them at each pause, or hears the last seconds again every 2 s. It needs
someone to say when a person speaks, or it invents words in silence; `level()` is the first try, a small model for it
(Silero, which RTen also has an example of) the second. **The wake word stays with the system's recogniser:** Whisper all
day long would empty a battery.

## 7. In which order

| | Step | What proves it | Weighs | Stop when |
|---|---|---|---|---|
| 1 | `experiments/models`: RTen with the **real** files, on the Mac. Your yes for the downloads (78 and 344 MB) | ten recorded sentences each in English and Spanish become words; five are said, and Whisper base hears them back | outside the app | the 8-bit Whisper does not run in RTen, or more than 1 word in 10 is wrong: then full size; then the second road |
| 2 | The same as a page, on this Mac, an ordinary laptop and a phone; with one thread and with the service worker's threads, in Chrome, Safari and Firefox | times and memory in a table; `memory:` is filled in | 0.8 MB packed, 1.0 with threads | 10 s of dictation take more than 5 s on the laptop: no Whisper in pages without a GPU. Threads fail in Safari, or disturb our page: one thread there |
| 3 | `model.md`: read, checked by the build, listed on the Models page; `system` and `local` are in it | tests; picking `system` changes nothing | about 400 lines, no crate | – |
| 4 | Fetch, check, keep, remove: computer, then page | tests with a server that cuts off, lies about the hash, ignores parts | about 500 lines; `ring` and `ureq` are here already; the page may need its own SHA-256 | – |
| 5 | `Hears`, the microphone's samples, the slot | the scripted listener's tests pass with a recorded file; a swap while listening | RTen: 9 crates of its own and 2 small others new to us; 2.9 MB; its crates built for speed [S1] | the app grows more than 5 MB |
| 6 | Phonemes and `Says`, English; then Spanish after a listener's yes | a list of 200 hard words; first sound within 1 s on a Mac | `uccharan` 3.6 MB, `tinyg2p` 1.6 [S1]; 3 crates | the English sounds worse than the Mac's own voice to you: keep Kokoro as a choice only |
| 7 | "Keep everything here", and the service worker | the network off, the page opens, hears and speaks | about 150 lines | it disturbs the Linux machine's preview |
| 8 | Only if step 2 says threads are not enough: ONNX Runtime for a page with a GPU | Kokoro there at 5× or more, the sound compared with the processor's | 7.1 MB packed, on demand | its sound differs: a fault of that kind was fixed only this month [24] |

**Step 1, done [S1].** Both files load. Words wrong in 100, ten sentences each in two of the Mac's voices: English **1**,
Spanish **7**. Kokoro heard back by Whisper: English 1 of 56, Spanish 2 of 52.

- **The stop rule (more than 1 in 10) is not met in clean sound.** With a little even noise (20 dB) Spanish goes over it:
  10 and 16 in 100, where English stays at 1 and 5. No person's voice was tried, and nobody has judged Kokoro's voice yet.
- So go on with RTen; and before Spanish dictation is offered, try the next road: Whisper base at full size (291 MB),
  then small at 8 bit (249 MB). ONNX Runtime is not needed for this.
- **Step 2, begun:** Chrome on this Mac, one thread: 12 s of dictation take about 2.5 s; Kokoro is slower than speech, so
  a page on one thread keeps the browser's voice. Not tried: a laptop, a phone, Safari, Firefox, threads.
- **Steps 5 and 6 weigh** 2.9 and 5 MB more, 7.9 together: over the 5 MB of step 5 once the signs are in. Spanish by
  tinyg2p instead of uccharan brings it to about 4.5.

Steps 3 and 4 are useful even if 5 and 6 never come: servers and the system are then picked in the same way.

**Not possible, honestly**

- **One program that has every model inside and is small.** Kokoro alone weighs 7 times the Mac app.
- **Kokoro without a wait in a page with one thread and no GPU.** The first sentence comes after a quarter more than it
  lasts [S1], on this Mac; an ordinary laptop will be slower, and there will be gaps. A page there should keep the browser's
  voice. With eight threads the wait was a fifth of that here; what a laptop does, step 2 finds out.
- **A GPU in every browser.** Chrome and Edge have it, Safari from version 26 on, Firefox only on Windows and new Macs,
  not on Android [25].
- **A promise that a page keeps its models.** The browser may clear them.
- **Swapping to any model by a file alone.** Only to one of a shape we have written.
- **Linux, Windows:** RTen should run there; no part of this was tried on either. **Android:** GPUI has no Android half yet.
- **Better than Whisper base for free.** Others hear better in this size, such as Moonshine (English, 2.9 wrong words in
  100 where Whisper base.en has 3.7 [7]). The new Phonon voice is tiny (22 MB) but may not be used commercially [18].
  With this standard each is one more shape, when we want it.

## 8. Yours to decide

1. **RTen first, ONNX Runtime only if step 2 asks for it?** The other way round gives a fast page at once, for C++ and
   7 MB more; or sherpa-onnx on the computer, for less code of ours and more C++. I advise RTen first.
2. ~~May I download the real weights for step 1?~~ Yes, and done. **Now: may I download a better Whisper for Spanish?**
   Base at full size, 291 MB, and small at 8 bit, 249 MB.
3. **Where does our smaller Kokoro live?** 163 MB instead of 341, in a place of yours on Hugging Face, published under
   your name. Or we use the 341 MB file that is there now.
4. **Leave out the dictionary made with espeak-ng?** It costs some rare English words. I advise leaving it out.
5. **Whisper base or small on a computer?** 78 against 250 MB. Base is enough for clean English [S1]. For Spanish I now advise
   trying small before deciding.
6. **How does a page get fast enough for Kokoro?** Threads: no C++, 0.2 MB more, but one reload on the first visit and a
   build with unstable compiler features. Or the graphics chip: 7 MB of C++, and not in every browser. Or neither, and
   pages keep the browser's voice. I advise trying threads in step 2, and the graphics chip only if they fail.

## 9. Sources

All read on 2026-12-23.

1. RTen: [source and examples](https://github.com/robertknight/rten/tree/main/crates/rten-examples), its
   [Kokoro example](https://github.com/robertknight/rten/blob/main/crates/rten-examples/src/kokoro.rs) (it says which file to use), and its
   [tests](https://github.com/robertknight/rten/tree/main/.github/workflows) (Mac, Linux on two processors, wasm).
2. GitHub's counts for each project: changes since 2026-09-23, who made them, archived or not.
3. [ort](https://github.com/pykeio/ort), 2.0.0-rc.15 of 2026-10-19.
4. Sizes of the files named in `ort-sys/build/download/dist.tsv`, asked with `curl -I`.
5. [candle 3420](https://github.com/huggingface/candle/pull/3420). [any-tts](https://github.com/TM9657/any-tts).
6. [candle 344](https://github.com/huggingface/candle/issues/344), open.
7. [speech-to-text 0.2](https://crates.io/crates/speech-to-text), 2026-11-26; the word errors are its author's (LibriSpeech, clean).
8. [tract 1634](https://github.com/sonos/tract/issues/1634), open since February 2025. Tried here: 0.22.7 and 0.23.12.
9. `examples/whisper.wasm/CMakeLists.txt` in [whisper.cpp](https://github.com/ggml-org/whisper.cpp): `USE_PTHREADS=1`.
10. [kjarni](https://github.com/kjarni-ai/kjarni), README of 2026-12-23; its wasm file's size from jsDelivr's list, 0.9.5.
11. [wavo](https://github.com/vladkens/wavo), README of 2026-12-18; the N100 time is its author's, for Russian.
12. [WhisperKit](https://github.com/argmaxinc/WhisperKit), 1.2.0 of 2026-12-18.
13. [kokoro-coreml](https://huggingface.co/mattmireles/kokoro-coreml), its author's run of 2026-10-23 on an iPhone 15 Pro Max, phonemes given.
    Also [FluidAudio](https://github.com/FluidInference/FluidAudio), 0.18.8.
14. [candle 4014](https://github.com/huggingface/candle/issues/4014), open. The types it misses are in 0.11.1 (`src/cpu/simd128.rs`). Built here for a
    page with `simd128`; not timed there.
15. `backends/web/env.rs` and `_telemetry.js` in [ort](https://github.com/pykeio/ort/tree/main/backends/web).
16. [onnxruntime 33251](https://github.com/microsoft/onnxruntime/issues/33251), about 1.30.0 on macOS.
17. [Kokoro's voices](https://huggingface.co/hexgrad/Kokoro-82M/blob/main/VOICES.md). There has been no newer Kokoro than 1.0 (its files last
    changed in April 2025) but one for Chinese.
18. Hugging Face's list of files for [whisper-base](https://huggingface.co/onnx-community/whisper-base),
    [its sisters](https://huggingface.co/onnx-community), [whisper.cpp's files](https://huggingface.co/ggerganov/whisper.cpp),
    [Kokoro in ONNX](https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX), [phonon](https://huggingface.co/gradium/phonon-13.3m-en).
    ONNX sizes are encoder and merged decoder together. The page's size: [our web.json](https://kaush4l.github.io/dry/web.json).
19. [speako](https://crates.io/crates/speako), 2026-12-16, its author's.
20. [tinyg2p](https://github.com/lars76/tinyg2p), 2026-12-18, its author's test. What its models learned from is not said there: ask before we ship it.
21. [misaki 51](https://github.com/hexgrad/misaki/issues/51), the author's answer.
22. [MDN, storage quotas](https://developer.mozilla.org/en-US/docs/Web/API/Storage_API/Storage_quotas_and_eviction_criteria), page of 2026-01-05.
23. [GitHub Pages limits](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits).
24. [onnxruntime 29807](https://github.com/microsoft/onnxruntime/issues/29807): wrong sound from Kokoro on an Intel chip; closed 2026-12-03.
25. [caniuse's data for WebGPU](https://github.com/Fyrd/caniuse/blob/main/features-json/webgpu.json).
26. [burn-onnx's Kokoro check](https://github.com/tracel-ai/burn-onnx/tree/main/crates/model-checks/kokoro), its figures of 2026-11-09, and
    [issue 371](https://github.com/tracel-ai/burn-onnx/issues/371), open. Read, not run.
27. [whisper-rs](https://codeberg.org/tazz4843/whisper-rs), 0.16.0 of 2026-03-12. The copy on GitHub is archived.
28. [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), 2.0.4 of 2026-12-09: its README, its list of changes ("Remove espeak-ng", 2.0.0), its
    [reasons](https://github.com/k2-fsa/sherpa-onnx/issues/3731), `offline-tts-kokoro-impl.h`, the `build.rs` of `sherpa-onnx-sys`, and the sizes of its
    release files. The smaller iPhone sizes may leave ONNX Runtime out. Read, not run.
29. [coi-serviceworker](https://github.com/gzuidhof/coi-serviceworker), MIT. Here a worker of six lines did the same.
30. [uccharan](https://github.com/cB-Sigma/uccharan), 1.2.2 of 2026-12-10: `docs/evaluation.md`, `NOTICE`, `DATA_LICENSES.md`, `lang/es.lang`.
