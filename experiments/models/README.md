# models: Whisper hears and Kokoro speaks, inside our own program

Step 1 of [docs/models.md](../../docs/models.md), and a first look at step 2, on one Mac (M4 Max), 2026-12-23. The
files are the real ones, 8-bit Whisper base and Kokoro at full size; RTen 0.28 runs them. Nothing of the app was changed.

**The answer:** both files load and work in RTen, on the Mac and in a page. **The plan's stop rule is not met**: in
clean sound 1 word in 100 is heard wrong in English and 7 in Spanish, and the rule is 10. But Spanish is near the limit,
and a little noise takes it over: see "With noise". Before Spanish dictation is offered, try the next road of the plan:
Whisper base at full size (291 MB), or Whisper small at 8 bit (249 MB). Both need the person's yes to the download.

## How well

| what was said | by | words wrong |
|---|---|---|
| 10 English sentences | the Mac's voice Samantha | 1 of 100 ("colour" written "color") |
| the same | the Mac's voice Daniel | 1 of 100 (the same one) |
| 10 Spanish sentences | the Mac's voice Mónica | 8 of 108 (7.4 in 100) |
| the same | the Mac's voice Paulina | 8 of 108 (7.4 in 100) |
| 5 English sentences | **Kokoro**, voice Heart | 1 of 56 ("colours" written "colors") |
| 5 Spanish sentences | **Kokoro**, voice Dora | 2 of 52 ("lavanda" heard as "la banda") |

- No person spoke: these are made voices, clear and even. A person at a microphone will be heard worse.
- That Whisper hears Kokoro says the words can be understood. It does **not** say the voice is pleasant, nor that the
  Spanish is good. A person has to listen: see "To listen".
- In a page the same sentences gave the same count in English, and 7 or 8 of 108 in Spanish.

**With noise** put evenly under the sound (`noisy.py`), words wrong in 100:

| the voice above the noise | Samantha | Daniel | Mónica | Paulina |
|---|---|---|---|---|
| none added | 1 | 1 | 7 | 7 |
| 20 dB, a little | 1 | 5 | **10** | **16** |
| 10 dB, a lot | 2 | 2 | **31** | **46** |

Whether that is Whisper base itself, its 8-bit file or our simple decoding (always the likeliest piece) is not known:
there was nothing here to compare with.

**In silence it invents:** 5 s of nothing gave "you" in English and "y" in Spanish; 5 s of soft noise "(water running)".
Something has to say when a person speaks, as the plan says.

## How fast

Other builds ran on this Mac at the same time (load 10 to 70), so these are what was seen, not the best possible.

| | Whisper: sound to picture | encoder | each piece of a word | 3 s said, words after | Kokoro, times as fast as speech |
|---|---|---|---|---|---|
| Mac, 12 threads (what RTen picks) | 20 ms | 70 to 90 ms | 6 ms | **0.2 s** | 6 to 10 |
| Mac, 1 thread | 20 ms | 0.5 s | 5 to 10 ms | 0.6 s | 1.5 to 1.7 |
| page, 1 thread | 1.8 to 2.0 s, the two together | | | **2.1 to 2.3 s** | **0.8** |
| page, 1 thread, the newer instructions (`relaxed`) | 1.7 s, the two together | | | 1.9 s | 0.83 to 1.0 |

- **12 seconds of dictation:** words 0.4 s after the end on the Mac, 2.5 s in a page.
- **First sound**, for a sentence of 3.3 s: 0.35 to 0.5 s on the Mac, and 0.1 s more when nothing was loaded. With every
  core taken by other builds it was once 2 s. In a page: 3.5 to 4.4 s, and gaps between sentences.
- Kokoro gives a sentence whole, so the first sound comes with the end of the first sentence's calculation.
- The page was Chrome without a window. No phone, no laptop, no Safari or Firefox, and no threads in a page.

**The app's release settings make this four to five times slower.** They build for size (`opt-level = "s"`), and then
Kokoro on one thread is slower than speech (3.3 s in 10.1 s, where it is 2.2 s). `Cargo.toml` here builds RTen's own
crates for speed and the rest for size: that costs 0.45 MB and gives the speed back. The app has to do the same.

## Memory, at its highest

| | Mac (footprint) | the file mapped, not read (a trial) | page |
|---|---|---|---|
| Whisper base, only loaded | 413 MB | 335 MB | |
| Whisper base, hearing | **575 to 595 MB** | 497 MB | 478 MB |
| Kokoro, only loaded | 689 MB | 347 MB | |
| Kokoro, speaking | **1,025 to 1,070 MB** | 727 MB | 682 MB |

- "Mapped" is RTen's feature `mmap` and `Model::load_mmap`: the system reads the file as needed. It takes a third off
  Kokoro for one more small crate and one `unsafe`. Worth taking on a computer. That code was a trial and is not kept here.
- 77 MB of Whisper become 413 because RTen writes 8-bit tables out in full when it loads. Without that step
  (`enable_optimization(false)` for the decoder) it is 96 MB loaded and 393 hearing, and each piece takes 16 ms, not 6.

## What it weighs

A release program, and what each part adds to an empty one of 0.29 MB:

| | Mac | page, packed |
|---|---|---|
| RTen with Whisper | 2.9 MB | 0.65 MB |
| RTen with Kokoro, no words to signs yet | 2.3 MB, built for size | 0.62 MB |
| English signs by the dictionary (`uccharan`) | 0.2 MB | 0.07 MB |
| a guess for an unknown English word (`tinyg2p`) | 1.6 MB | 1.0 MB |
| Spanish signs (`uccharan`) | **3.4 MB**: it brings the rules of all its languages | 0.8 MB |
| **all of it** | **7.9 MB** | **2.9 MB** (6.6 unpacked) |

The rows for a page are built for size but the last; RTen built for speed adds about 0.2 MB packed.

**Crates:** 14 the app does not have: nine of RTen, `typeid` and `fastrand-contrib` under it, `uccharan`, `tinyg2p` and
`unicode-normalization` under that. All in Rust, no C.

## What was not as the plan said

- **RTen needs its feature `random` for Kokoro**: its graph makes noise (`RandomUniformLike`). So the same sentence is
  never twice the same file, bit for bit.
- **This Kokoro takes only a whole number as its speed**, 1 or 2. "Slower" and "a little faster" need another export,
  or stretching the sound afterwards.
- It gives **how long each sign lasts** (`duration`), which is what marking the word being said needs. Not used yet.
- **`vocab.json` ends at 50257.** The ids of the languages and of "write it down" are not in it; they are in `whisper.rs`.
- **`uccharan` can join English with the gold dictionary alone.** It picks the reading of "read" and "record", and says
  numbers, money and years. "5:30" it dropped without a word, so times are ours to write out first.
- **`tinyg2p` alone can do Spanish too**: the five sentences were heard with the same 2 mistakes. It would save 3.4 MB,
  but leaves numbers as digits, so that part would be ours. A Spanish speaker should hear both (step 6).
- Foreign names are weak: "Chrome" in a Spanish sentence was heard as "trome", "kubectl" as "Quebecal".

## To see it

```sh
cargo test                                             # without the files
cargo test -- --include-ignored                        # with them: Kokoro says it, Whisper hears it
cargo build --release
sh sounds.sh /tmp/said                                 # the Mac's voices, into files
target/release/models hear es /tmp/said/es-monica-*.wav > /tmp/heard.txt
target/release/models score sentences/hear-es.txt /tmp/heard.txt
target/release/models say en sentences/say-en.txt listen/mac
sh page/build.sh && node page/check.mjs /tmp/said listen/page     # or: sh page/build.sh relaxed
cargo build --release --examples                       # the programs that were weighed
```

The files are read from `~/Library/Caches/dry-models` (or `DRY_MODELS`): `whisper-base/` with `encoder.onnx`,
`decoder.onnx`, `vocab.json`, and `kokoro/` with `kokoro.onnx`, `af_heart.bin`, `ef_dora.bin`, `us_gold.json`. Their
addresses and hashes are in docs/models.md, section 3. They are never committed.

**To listen:** `listen/mac` and `listen/page` have what Kokoro said, five sentences in each language. They are not
committed; the commands above make them again.

**Before it moves:** the person has listened to both languages and wants the voice; Spanish has been heard from a real
person, with this Whisper and a larger one; and the numbers of a laptop and a phone are in (step 2).
