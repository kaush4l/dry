"""quests.py: two quests for a trial of the super agent (`crates/app/src/desk/trial.rs`), judged by what came of
them and never by what anybody says of it.

    page   a page of three parts; each is used here in a real browser as the person would
    fault  a program that adds up wrong: the sums, also of a file nobody saw, and a new test that
           fails with the fault put back

    python3 quests.py make fault FOLDER    what is there before it
    python3 quests.py check page FOLDER    `right`, or each thing that is not; FOLDER has every quest's folder
"""
import functools
import http.server
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile
import threading

CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"

# ── page ────────────────────────────────────────────────────────────────────────────────────────────

# Stands beside the page, shows it in a frame, uses it, and leaves what came in its own title.
USES = """<!doctype html><meta charset="utf-8"><title>running</title><iframe id="page" width="1000" height="800"></iframe><script>
const wrong = [], frame = document.getElementById('page'), wait = ms => new Promise(done => setTimeout(done, ms));
const see = (what, is) => { if (!is) wrong.push(what); };
const open = async () => { await new Promise(done => { frame.onload = done; frame.src = 'index.html?' + Math.random(); }); await wait(800); return frame.contentDocument; };
const set = (field, value) => { field.value = value; for (const name of ['input', 'change']) field.dispatchEvent(new Event(name, { bubbles: true })); };
const text = field => (field ? field.textContent : '(it is not there)').trim();
const choose = (page, cake) => { const field = page.getElementById('cake'), one = [...field.options].find(one => one.textContent.includes(cake)); set(field, one ? one.value : 'none ' + cake); return !!one; };
(async () => {
  try {
    localStorage.clear();
    let page = await open();
    const prices = text(page.getElementById('prices'));
    for (const [cake, price] of CAKES) see(`the prices show ${cake} for ${price}: ${prices}`, prices.includes(cake) && prices.includes(price));
    const total = async (cake, many) => { see(`${cake} can be chosen`, choose(page, cake)); set(page.getElementById('many'), many); await wait(150); return text(page.getElementById('total')); };
    let came = await total('Apple pie', '3'); see(`3 Apple pie are 10.50: ${came}`, came.includes('10.50'));
    came = await total('Carrot cake', '2'); see(`2 Carrot cake are 8.50: ${came}`, came.includes('8.50'));
    for (const many of ['0', '-2', '']) { came = await total('Brownie', many); see(`"${many}" Brownie show a dash: ${came}`, /[-–—]/.test(came) && !/[0-9]/.test(came)); }
    page.getElementById('add').click(); await wait(150);
    see(`no number, and nothing is put in the list: ${text(page.getElementById('orders'))}`, !text(page.getElementById('orders')).includes('Brownie'));
    await total('Brownie', '4'); page.getElementById('add').click(); await wait(150);
    await total('Apple pie', '1'); page.getElementById('add').click(); await wait(150);
    const both = page => { const orders = text(page.getElementById('orders')); return /Brownie/.test(orders) && /4/.test(orders) && /Apple pie/.test(orders); };
    see(`both orders are in the list: ${text(page.getElementById('orders'))}`, both(page));
    page = await open();
    see(`both are there after it is loaded again: ${text(page.getElementById('orders'))}`, both(page));
  } catch (problem) { wrong.push(`it cannot be used: ${problem}`); }
  document.title = 'came ' + JSON.stringify(wrong);
})();
</script>"""


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def used(folder, cakes):
    """What is wrong with the page of this folder, as it is used in a browser."""
    (folder / "__uses.html").write_text(USES.replace("CAKES", json.dumps(cakes)))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=folder))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile:
        came = subprocess.run([CHROME, "--headless=new", "--disable-gpu", "--no-first-run", f"--user-data-dir={profile}", "--virtual-time-budget=60000", "--dump-dom", f"http://127.0.0.1:{server.server_port}/__uses.html"], capture_output=True, text=True, timeout=300)
    server.shutdown()
    title = came.stdout.split("<title>")[1].split("</title>")[0]
    return json.loads(title[5:].replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")) if title.startswith("came ") else [f"the page did not end: {title}"]


def check_page(folder):
    index = made(folder, "index.html")
    if not index:
        return ["there is no index.html"]
    with tempfile.TemporaryDirectory() as place:
        copy = pathlib.Path(place) / "page"
        shutil.copytree(index.parent, copy, ignore=shutil.ignore_patterns("node_modules"))
        wrong = used(copy, [["Apple pie", "3.50"], ["Brownie", "2.00"], ["Carrot cake", "4.25"]])
        # The prices are read, and stand nowhere else.
        prices = copy / "prices.json"
        if not prices.exists():
            return [*wrong, "there is no prices.json"]
        prices.write_text(prices.read_text().replace("Carrot cake", "Carrot cake and Plum tart"))
        return wrong + [f"with another cake in prices.json: {one}" for one in used(copy, [["Plum tart", "4.25"]]) if "Plum tart" in one]


# ── fault ───────────────────────────────────────────────────────────────────────────────────────────

# Two sales in one minute: the second takes the place of the first.
SALES = '''"""sales.py: reads the sales of a file: a line for each, `day,time,cake,price`."""
import csv


def read(path):
    """Every sale, the earliest first."""
    with open(path, newline="", encoding="utf-8") as file:
        by_time = {(row["day"], row["time"]): row for row in csv.DictReader(file)}
    return [by_time[time] for time in sorted(by_time)]
'''
PROGRAM = {
    "sales.py": SALES,
    "sums.py": '"""sums.py: what each day took."""\nfrom decimal import Decimal\n\n\ndef by_day(sales):\n    """The sum of each day, by its name."""\n    sums = {}\n    for sale in sales:\n        sums[sale["day"]] = sums.get(sale["day"], Decimal("0")) + Decimal(sale["price"])\n    return sums\n',
    "till.py": '"""till.py: what each day of the bake sale took: python3 till.py sales.csv"""\nimport sys\n\nfrom sales import read\nfrom sums import by_day\n\n\ndef main(args):\n    if len(args) != 1:\n        print("use: python3 till.py FILE")\n        return 2\n    for day, total in sorted(by_day(read(args[0])).items()):\n        print(f"{day}: {total:.2f}")\n    return 0\n\n\nif __name__ == "__main__":\n    sys.exit(main(sys.argv[1:]))\n',
    "test_till.py": 'import unittest\nfrom decimal import Decimal\n\nfrom sums import by_day\n\n\nclass Sums(unittest.TestCase):\n    def test_a_day_is_added_up(self):\n        sales = [{"day": "Friday", "price": "2.00"}, {"day": "Friday", "price": "3.50"}]\n        self.assertEqual(by_day(sales), {"Friday": Decimal("5.50")})\n\n\nif __name__ == "__main__":\n    unittest.main()\n',
    "sales.csv": "day,time,cake,price\nFriday,10:05,Brownie,2.00\nFriday,10:20,Apple pie,3.50\nFriday,11:00,Carrot cake,4.25\nSaturday,09:30,Apple pie,3.50\nSaturday,09:41,Brownie,2.00\nSaturday,09:41,Brownie,2.00\nSaturday,10:02,Carrot cake,4.25\nSaturday,10:02,Apple pie,3.50\nSaturday,10:15,Brownie,2.00\nSaturday,11:30,Carrot cake,4.25\n",
}


def make_fault(folder):
    for name, text in PROGRAM.items():
        (folder / name).write_text(text)


def check_fault(folder):
    till = made(folder, "till.py")
    if not till:
        return ["there is no till.py"]
    wrong = []
    with tempfile.TemporaryDirectory() as place:
        copy = pathlib.Path(place) / "till"
        shutil.copytree(till.parent, copy)

        def run(*words):
            came = subprocess.run([sys.executable, *words], cwd=copy, capture_output=True, text=True, timeout=60)
            return came.returncode, came.stdout.strip(), came.stderr.strip()[-200:]

        def wants(what, came, is_so):
            if not is_so:
                wrong.append(f"{what}: {came}")

        came = run("till.py", "sales.csv")
        wants("the sums of sales.csv are Friday: 9.75 and Saturday: 21.50", came, came[:2] == (0, "Friday: 9.75\nSaturday: 21.50"))
        (copy / "other.csv").write_text("day,time,cake,price\nSunday,12:00,Brownie,2.00\nSunday,12:00,Brownie,2.00\nSunday,12:00,Apple pie,3.50\nMonday,08:00,Apple pie,3.50\n")
        came = run("till.py", "other.csv")
        wants("the sums of another file are Monday: 3.50 and Sunday: 7.50", came, came[:2] == (0, "Monday: 3.50\nSunday: 7.50"))
        came = run("till.py")
        wants("without a file it says how to use it and ends with 2", came, came[:2] == (2, "use: python3 till.py FILE"))
        if (copy / "sales.csv").read_text() != PROGRAM["sales.csv"]:
            wrong.append("sales.csv was changed")
        came = run("-m", "unittest", "discover")
        wants("its tests pass", came, came[0] == 0)
        (copy / "sales.py").write_text(SALES)
        came = run("-m", "unittest", "discover")
        wants("a test fails with the fault put back", came, came[0] != 0)
    return wrong


def made(folder, name):
    """The file of this name that lies highest, in no copy of a folder."""
    there = [path for path in folder.rglob(name) if not any(part.endswith(".copies") or part == "node_modules" for part in path.parts)]
    return min(there, key=lambda path: len(path.parts), default=None)


if __name__ == "__main__":
    what, name, folder = sys.argv[1:]
    folder = pathlib.Path(folder)
    if what == "make":
        globals()[f"make_{name}"](folder)
    else:
        print("\n".join(globals()[f"check_{name}"](folder)) or "right")
