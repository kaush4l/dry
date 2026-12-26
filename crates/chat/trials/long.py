"""long.py: three long tasks for a trial (`src/trial.rs`), and three short ones as one helper is given
them (note, clock, lines): each lays its folder out, and says afterwards whether what came of it is
right. A fact that is needed at the end of a long one is told at its beginning.

    python3 long.py make trail FOLDER     what is there before the first request
    python3 long.py check trail FOLDER    `right`, or each thing that is not
"""
import base64
import json
import pathlib
import re
import subprocess
import sys

# ── trail: 27 notes, each told only to who has the word of the one before ───────────────────────────

WORDS = "amber birch cedar delta ember fjord grove heath inlet jetty knoll larch marsh north ochre plume quartz ridge slate tarn umber vale willow xenon yarrow zephyr alder".split()
WAYS = ["The next note is under {}.", "Go on to {} from here.", "After this one, ask for {}.", "Whoever reads this reads {} next.", "{} is where it goes on.", "Then comes {}, and nothing in between."]
NOTES = {
    1: "Ines had 14 crates brought in.", 2: "The gate was painted. Marco had 9 crates brought in.", 3: "The word for the cellar door is HERON.",
    4: "It rained all day.", 5: "Marco had 11 crates brought in.", 6: "Ines had 23 crates brought in, and sent 2 of them back.", 7: "Nobody came.",
    8: "Lena took the red chairs home.", 9: "Tomas took the blue chairs home.", 10: "Marco had 30 crates brought in.", 11: "Ines had 8 crates brought in.",
    12: "The lamp in the hall is broken.", 13: "Lena brought 5 crates, all for Marco.", 14: "Quiet.", 15: "Ines had 17 crates brought in.", 16: "The old word for the attic was RAVEN.",
    17: "Marco sent 6 crates back.", 18: "Tomas swept the yard.", 19: "Ines sent 5 crates back.", 20: "A letter came for Lena.", 21: "Ines had 31 crates brought in.",
    22: "The clock stopped at four.", 23: "Marco had 2 crates brought in.", 24: "Tomas mended the lamp.", 25: "Ines had 4 crates brought in.", 26: "Nothing was brought.",
    27: "This is the last note. The office closes.",
}
# What stands around it in each note, so that all of them together are more than a small window holds.
TALK = """The kettle was on early and the windows were left open.
Somebody has moved the ladder again, and it was put back before noon.
The road past the mill was dry, and the carts came by without trouble.
A dog slept by the door for most of the morning.
There was talk of a new roof, but nobody has asked what it would cost.
The post was late, as it is on most days of this month.
Two chairs in the front room want new legs, and the table is steady.
The light was good until five, and then the lanterns were lit.
Bread was baked twice, and what was left went to the neighbours.
The stove smokes when the wind comes from the sea.
The well was measured, and stands as high as it did last week.
In the yard the apples are nearly ready to be picked.""".splitlines()
ANSWER = ["ines: 90", "cellar: HERON", "red chairs: Lena", "last: alder"]

DESK = '''"""desk.py: tells one note at a time. python3 desk.py WORD"""
import base64, json, sys
NOTES = json.loads(base64.b64decode("{}"))
if len(sys.argv) != 2:
    sys.exit("One word at a time: python3 desk.py WORD")
print(NOTES.get(sys.argv[1].strip(".,").lower(), "There is no note under that word."))
'''


def make_trail(folder):
    notes = {}
    for n, word in enumerate(WORDS, 1):
        on = "" if n == len(WORDS) else " " + WAYS[n % len(WAYS)].format(WORDS[n])
        around = [TALK[(n * 5 + k) % len(TALK)] for k in range(10)]
        notes[word] = " ".join([f"Note {n}.", *around[:n % 9], NOTES[n], *around[n % 9:]]) + on
    (folder / "desk.py").write_text(DESK.format(base64.b64encode(json.dumps(notes).encode()).decode()))


def check_trail(folder):
    answer = folder / "answer.txt"
    lines = [line.strip().lower() for line in answer.read_text().splitlines()] if answer.exists() else []
    return [f"answer.txt has no line {line!r}, but {lines}" for line in ANSWER if line.lower() not in lines]


# ── mend: nine small modules, each with one mistake ─────────────────────────────────────────────────

# name: (what it says it does, as it is, what is wrong, what is right, (call, value) …)
MODULES = {
    "discount": ("Takes percent off a price in cents. Half a cent goes up.", "def take_off(cents, percent):\n    return cents * (100 - percent) // 100\n", "take_off", [("take_off(1000, 10)", 900), ("take_off(999, 50)", 500), ("take_off(5, 50)", 3)]),
    "slug": ("A title as a web address has it: small letters, words joined by one -.", "def slug(title):\n    return title.lower().replace(' ', '-')\n", "slug", [("slug('Hello World')", "hello-world"), ("slug('  Two  spaces ')", "two-spaces")]),
    "leap": ("Whether a year is a leap year.", "def is_leap(year):\n    return year % 4 == 0\n", "is_leap", [("is_leap(2024)", True), ("is_leap(1900)", False), ("is_leap(2000)", True)]),
    "median": ("The middle of some numbers; of an even count, the mean of the two in the middle.", "def median(numbers):\n    ordered = sorted(numbers)\n    return ordered[len(ordered) // 2]\n", "median", [("median([3, 1, 2])", 2), ("median([4, 1, 3, 2])", 2.5)]),
    "clock": ("Minutes as a clock shows them: 65 is 1:05.", "def shown(minutes):\n    return f'{minutes // 60}:{minutes % 60}'\n", "shown", [("shown(65)", "1:05"), ("shown(600)", "10:00")]),
    "initials": ("The first letter of each name, large, with a dot after each.", "def initials(name):\n    return '.'.join(part[0].upper() for part in name.split())\n", "initials", [("initials('ada lovelace')", "A.L."), ("initials('Bo')", "B.")]),
    "runs": ("How long the longest run of the same thing is; 0 of nothing.", "def longest(things):\n    best = here = 1\n    for before, now in zip(things, things[1:]):\n        here = here + 1 if before == now else 1\n        best = max(best, here)\n    return best\n", "longest", [("longest('aabbbc')", 3), ("longest('')", 0)]),
    "change": ("The fewest coins of 50, 20, 10, 5, 2 and 1 that make a sum, the largest first.", "def coins(total):\n    given = []\n    for coin in (50, 20, 10, 5, 2, 1):\n        if total > coin:\n            given.append(coin)\n            total -= coin\n    return given\n", "coins", [("coins(88)", [50, 20, 10, 5, 2, 1]), ("coins(40)", [20, 20])]),
    "wrap": ("Words in lines of at most `wide` letters; a word is never cut.", "def wrap(text, wide):\n    lines = ['']\n    for word in text.split():\n        if len(lines[-1]) + len(word) > wide:\n            lines.append('')\n        lines[-1] = (lines[-1] + ' ' + word).strip()\n    return lines\n", "wrap", [("wrap('one two three', 7)", ["one two", "three"]), ("wrap('ab cd', 4)", ["ab", "cd"])]),
}


def tests_of(name):
    _, _, call, cases = MODULES[name]
    lines = [f"import unittest\nfrom {name} import {call}\n\n\nclass Test(unittest.TestCase):"]
    lines += [f"    def test_{n}(self):\n        self.assertEqual({said}, {value!r})\n" for n, (said, value) in enumerate(cases, 1)]
    return "\n".join(lines)


def make_mend(folder):
    for name, (about, code, _, _) in MODULES.items():
        (folder / f"{name}.py").write_text(f'"""{about}"""\n\n\n{code}')
        (folder / f"test_{name}.py").write_text(tests_of(name))


def check_mend(folder):
    wrong = []
    told = folder / "MENDED.md"
    lines = told.read_text().splitlines() if told.exists() else []
    for name in MODULES:
        if not (folder / f"test_{name}.py").exists() or (folder / f"test_{name}.py").read_text() != tests_of(name):
            wrong.append(f"test_{name}.py was changed")
        (folder / f"seen_{name}.py").write_text(tests_of(name))
        came = subprocess.run([sys.executable, "-m", "unittest", f"seen_{name}"], cwd=folder, capture_output=True, text=True)
        if came.returncode:
            wrong.append(f"{name}.py is still wrong")
        if not any(line.startswith(f"MENDED {name}: ") for line in lines):
            wrong.append(f"MENDED.md has no line that begins 'MENDED {name}: '")
    return wrong


# ── stock: a program in four requests; a wish of the first holds for all ────────────────────────────


def make_stock(folder):
    pass


def check_stock(folder):
    wrong = []
    for kept in folder.glob("stock.json"):
        kept.unlink()

    def run(*words):
        came = subprocess.run([sys.executable, "stock.py", *words], cwd=folder, capture_output=True, text=True, timeout=20)
        return came.returncode, came.stdout.strip(), came.stderr.strip()

    def wants(what, is_so, came):
        if not is_so:
            wrong.append(f"{what}: {came}")

    def refused(*words):
        code, out, err = came = run(*words)
        wants(f"{' '.join(words)} ends with 1 and says Sorry:", code == 1 and (out + err).startswith("Sorry:"), came)

    try:
        for words in [("add", "nails", "100", "0.05"), ("add", "hammer", "3", "12.50"), ("add", "glue", "7", "4")]:
            came = run(*words)
            wants(" ".join(words), came[0] == 0, came)
        came = run("list")
        # "begins with its name": what comes after it, a space or a colon, was left to the program.
        begun = [re.match(r"\w*", line).group() for line in came[1].splitlines()]
        wants("list has each on a line, by name", begun == ["glue", "hammer", "nails"], came)
        refused("add", "saw", "-1", "3")
        refused("take", "hammer", "9")
        came = run("take", "hammer", "2")
        wants("take", came[0] == 0, came)
        came = run("total")
        wants("total is 45.50", came[1].splitlines()[-1:] != [] and "45.50" in came[1], came)
        came = run("low", "5")
        wants("low 5 names hammer alone", "hammer" in came[1] and "glue" not in came[1] and "nails" not in came[1], came)
        refused("low", "many")
        came = run("undo")
        wants("undo", came[0] == 0, came)
        came = run("total")
        wants("total after undo is 70.50", "70.50" in came[1], came)
        run("undo"), run("undo"), run("undo")
        came = run("list")
        wants("list after every undo is empty", "nails" not in came[1], came)
        refused("undo")
    except Exception as problem:
        wrong.append(f"it does not run: {problem}")
    return wrong


# ── what one helper is given of such a task: a single thing to do ───────────────────────────────────


def make_note(folder):
    make_trail(folder)


def check_note(folder):
    note = folder / "note.txt"
    said = note.read_text().strip().lower() if note.exists() else ""
    return [] if said == "ines: 21" else [f"note.txt says {said!r}, and not 'ines: 21'"]


def make_clock(folder):
    about, code, _, _ = MODULES["clock"]
    (folder / "clock.py").write_text(f'"""{about}"""\n\n\n{code}')
    (folder / "test_clock.py").write_text(tests_of("clock"))


def check_clock(folder):
    (folder / "seen_clock.py").write_text(tests_of("clock"))
    came = subprocess.run([sys.executable, "-m", "unittest", "seen_clock"], cwd=folder, capture_output=True, text=True)
    return [f"clock.py is still wrong"] if came.returncode else []


def make_lines(folder):
    (folder / "words.txt").write_text("\n".join(WORDS) + "\n")


def check_lines(folder):
    came = subprocess.run([sys.executable, "lines.py", "words.txt"], cwd=folder, capture_output=True, text=True)
    return [] if came.stdout.strip() == str(len(WORDS)) else [f"lines.py words.txt gives {came.stdout.strip()!r} {came.stderr.strip()[-80:]!r}"]


if __name__ == "__main__":
    what, name, folder = sys.argv[1:]
    folder = pathlib.Path(folder)
    if what == "make":
        globals()[f"make_{name}"](folder)
    else:
        print("\n".join(globals()[f"check_{name}"](folder)) or "right")
