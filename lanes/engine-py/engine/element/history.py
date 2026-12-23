"""element/history.rs: # History. This engine's messages, the history of actions. Read from the store when
the engine is made, written to it as each comes. The message that is the quest is not written twice."""

from engine.element import Element
from engine.history import MessageStore
from engine.message import Message, Role


class History(Element):
    title = "History"
    hint = "every message before this one, one a line: [role] words"
    store: MessageStore
    engine: str
    messages: list[Message] = []
    quest_at: int | None = None  # which message is this request's quest

    def model_post_init(self, _context: object) -> None:
        self.messages = self.store.load(self.engine)

    def add(self, role: Role, words: str) -> None:
        message = Message(role=role, words=words)
        self.messages.append(message)
        self.store.append(self.engine, message)

    def write(self) -> str:
        lines = [f"[{m.role}] {m.words}" for n, m in enumerate(self.messages) if n != self.quest_at]
        return "\n".join(lines) or "(nothing yet)"
