"""error.rs: one error type, three kinds.

    pub enum Error {
        File { place: String, message: String },   // a file or a row could not be read
        Parse(String),                            // the model's words could not be read
        Stopped(String),                          // the engine's flow ended without a reply
    }

Where Rust returns Err(Error::File { … }), Python raises FileError(…).
"""


class Error(Exception):
    """pub enum Error"""


class FileError(Error):
    """Error::File. `place` says where: a file and line ('counter.md:5'), or a table and row."""

    def __init__(self, place: str, message: str):
        super().__init__(f"{place}: {message}")
        self.place = place
        self.message = message


class ParseError(Error):
    """Error::Parse"""


class Stopped(Error):
    """Error::Stopped"""
