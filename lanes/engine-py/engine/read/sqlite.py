"""read/sqlite.rs: one table per kind of record, named after its struct: EngineSpec rows in table EngineSpec.

Its columns are the record's fields. A list is written 'a, b'; a pointer is the other record's name.
"""

import sqlite3

from engine.error import FileError
from engine.read import Places, Raw, Reader
from engine.record import Record


class SqliteReader(Reader):
    def __init__(self, db: sqlite3.Connection):
        self.db = db
        self.db.row_factory = sqlite3.Row

    def raw(self, kind: type[Record], name: str) -> tuple[Raw, Places]:
        table = kind.table()
        try:
            row = self.db.execute(f'SELECT * FROM "{table}" WHERE name = ?', (name,)).fetchone()
        except sqlite3.OperationalError as e:
            raise FileError(f"table {table}", str(e)) from None
        if row is None:
            raise FileError(f"table {table}", f"no row named {name!r}")
        raw: Raw = {key: row[key] for key in row.keys() if row[key] is not None}
        return raw, lambda key: f"table {table}, row {name!r}"
