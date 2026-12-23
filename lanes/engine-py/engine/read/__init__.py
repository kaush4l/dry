"""read/mod.rs: where records come from. A reader says where; the record's type says what.

    pub trait Reader {
        // Each reader: the values as written, and where each key was written.
        fn raw(&self, kind: &Kind, name: &str) -> Result<(Raw, Places), Error>;
        // Every reader, the same: lists split, pointers followed, types checked.
        fn read<R: Record>(&self, name: &str) -> Result<R, Error>;
    }
"""

from abc import ABC, abstractmethod
from typing import Callable, get_args, get_origin

from pydantic import ValidationError

from engine.error import FileError
from engine.record import Record

type Raw = dict[str, object]  # a key and its value, as written
type Places = Callable[[str], str]  # a key → where it was written, for errors


class Reader(ABC):
    @abstractmethod
    def raw(self, kind: type[Record], name: str) -> tuple[Raw, Places]: ...

    def read[R: Record](self, kind: type[R], name: str) -> R:
        raw, place = self.raw(kind, name)
        values = {**kind.defaults, **{k: v for k, v in raw.items() if v not in (None, "")}}
        for key, field in kind.model_fields.items():
            value = values.get(key)
            if not isinstance(value, str):
                continue
            try:
                if get_origin(field.annotation) is list:  # written 'a, b'
                    items = [v.strip() for v in value.split(",") if v.strip()]
                    inner = get_args(field.annotation)[0]
                    values[key] = [self.read(inner, i) for i in items] if is_record(inner) else items
                elif is_record(field.annotation):  # a pointer
                    values[key] = self.read(field.annotation, value)
            except FileError as error:
                raise FileError(place(key), f"{key}: {error}") from None
        try:
            return kind(**values)
        except ValidationError as e:
            first = e.errors()[0]
            key = str(first["loc"][0]) if first["loc"] else ""
            raise FileError(place(key), f"{key}: {first['msg']}") from None


def is_record(annotation: object) -> bool:
    return isinstance(annotation, type) and issubclass(annotation, Record)
