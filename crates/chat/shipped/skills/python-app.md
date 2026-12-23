---
description: How to build a program in Python here: its files, its tests, its data.
---
Python 3 and its standard library are here, except `readline`. Use what it has before you install anything: `pip install` works for packages written in Python, takes a while, and each goes in `requirements.txt`. There may be no curl: fetch with `urllib.request`.
- Data that must last goes in SQLite (`sqlite3`) or a JSON file. A file that is there and cannot be read is renamed to `<name>.damaged-<time>` before anything is saved, and the person is told so: it is never written over, and never taken for an empty list. Commands and their arguments: `argparse`. Pages: `http.server`.
- Put the logic in a module that prints nothing and reads no arguments, e.g. `store.py`. Put the command line in another, e.g. `app.py`, that ends with `if __name__ == "__main__": main()`.
- Put the tests in `test_store.py`, with `unittest`. Each test uses a file of its own in `tempfile.TemporaryDirectory()`, never the real data; close a database before its folder goes. Run them: `python3 -m unittest -v`.
- A mistake of the person's gives one plain sentence and exit code 1, not a traceback.
- A command here cannot be typed into: a program that asks for input is given it, `printf 'yes\n' | python3 app.py`.
- A server goes on by itself: terminal.start(web, python3 app.py). Let it listen on 127.0.0.1, port 8000, then see its page with preview.look.
- [ ] check: `python3 -m unittest -v` finds the tests, and they pass
