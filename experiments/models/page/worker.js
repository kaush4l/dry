// The worker of one role: it loads the wasm and the model's files, works, and posts what came with the times.
import init, { Ear, Mouth, samples } from "/built/models.js";

const bytes = async (path) => {
  const answer = await fetch(path);
  if (!answer.ok) throw new Error(`${path}: ${answer.status}`);
  return new Uint8Array(await answer.arrayBuffer());
};
const timed = (work) => { const start = performance.now(); const got = work(); return [got, performance.now() - start]; };

const ROLES = {
  async hear({ language, files }) {
    const parts = await Promise.all(["encoder.onnx", "decoder.onnx", "vocab.json"].map((name) => bytes(`/models/whisper-base/${name}`)));
    const [ear, load] = timed(() => new Ear(...parts));
    const heard = [];
    for (const file of files) {
      const sound = samples(await bytes(`/sound/${file}`));
      const [, look] = timed(() => ear.look(sound));
      const [words, decode] = timed(() => ear.words(language));
      heard.push({ file, seconds: sound.length / 16000, look, decode, words });
    }
    return { load, heard };
  },
  async say({ language, lines }) {
    const [kokoro, gold, voice] = await Promise.all(["kokoro.onnx", "us_gold.json", language === "es" ? "ef_dora.bin" : "af_heart.bin"].map((name) => bytes(`/models/kokoro/${name}`)));
    const [mouth, load] = timed(() => new Mouth(kokoro, new TextDecoder().decode(gold)));
    const said = [];
    for (const [n, line] of lines.entries()) {
      const [sound, took] = timed(() => mouth.say(line, language, voice));
      await fetch(`/said/page-${language}-0${n + 1}`, { method: "POST", body: sound });
      said.push({ line, seconds: sound.length / 24000, took });
    }
    return { load, said };
  },
};

onmessage = async ({ data }) => {
  try {
    const { memory } = await init();
    const got = await ROLES[data.role](data);
    // A wasm memory only grows, so its size at the end is also the most it ever was.
    postMessage({ ...got, memory: memory.buffer.byteLength });
  } catch (why) {
    postMessage({ failed: String(why) });
  }
};
