---
description: write a program or script in Python
tools: files, terminal.run
---
Use what the standard library has before you install anything: a `pip install` takes a while, and each goes in `requirements.txt`. Fetch with `urllib.request`: not every machine has curl. Where pip says that the environment is managed by something else, make one of the project's own: `python3 -m venv .venv`, then `.venv/bin/python`.
For a program of several files, write all of them first, short: each function named, with its arguments, one line that says what it does, and an empty body (`raise NotImplementedError`). Run it, so that a mistake in how they fit together shows while it is small. Then fill in one part at a time.
- Data that must last goes in SQLite (`sqlite3`) or a JSON file. A file that is there and cannot be read is renamed to `<name>.damaged-<time>` before anything is saved, and the person is told so: it is never written over, and never taken for an empty list. Commands and their arguments: `argparse`. Pages: `http.server`.
- Put the logic in a module that prints nothing and reads no arguments, e.g. `store.py`. Put the command line in another, e.g. `app.py`, that ends with `if __name__ == "__main__": main()`.
- Put the tests in `test_store.py`, with `unittest`. Each test uses a file of its own in `tempfile.TemporaryDirectory()`, never the real data; close a database before its folder goes. Run them: `python3 -m unittest -v`.
- A mistake of the person's gives one plain sentence and exit code 1, not a traceback.
- A command here cannot be typed into: a program that asks for input is given it, `printf 'yes\n' | python3 app.py`.
- A server goes on by itself: terminal.start(web, python3 app.py). Let it listen on 127.0.0.1, port `int(os.environ.get("PORT", 8000))`: that is the port of your folder. Then see its page with preview.look: the skill web-app brings both.
A script of one file needs no tests of its own: run it as the person will, with right input and with one wrong input. A program of several files is done once `python3 -m unittest -v` finds its tests and they pass.

An example, from another task:
think [I write the script and run it.]
act [files.write(greet.py, <<<
import sys

print(f"Hello, {sys.argv[1]}")
>>>), terminal.run(python3 greet.py Ada)]
