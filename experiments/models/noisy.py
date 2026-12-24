"""Puts even noise under wav files: python3 -I noisy.py <decibels the voice is above it> <folder to> <file.wav>...
With no file it makes 5 s of silence and 5 s of noise alone, to see what is heard in nothing."""
import array, math, os, random, sys, wave

random.seed(1)
above, folder, files = float(sys.argv[1]), sys.argv[2], sys.argv[3:]
os.makedirs(folder, exist_ok=True)


def write(name, samples):
    with wave.open(os.path.join(folder, name), "wb") as out:
        out.setparams((1, 2, 16000, 0, "NONE", ""))
        out.writeframes(array.array("h", (max(-32768, min(32767, round(s))) for s in samples)).tobytes())


for file in files:
    with wave.open(file) as sound:
        samples = array.array("h", sound.readframes(sound.getnframes()))
    loud = math.sqrt(sum(s * s for s in samples) / len(samples))
    write(os.path.basename(file), (s + random.gauss(0, loud * 10 ** (-above / 20)) for s in samples))
if not files:
    write("silence.wav", [0] * 80000)
    write("noise.wav", (random.gauss(0, 300) for _ in range(80000)))
