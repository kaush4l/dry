"""inference/scripted.rs: stands in for a model, giving back fixed answers in order. For tests and demos.
Its tokenizer stands in too: one token a word."""

from engine.inference import Inference


class Scripted(Inference):
    answers: list[str]

    def ask(self, prompt: str) -> str:
        return self.answers.pop(0)

    def count(self, text: str) -> int | None:
        return len(text.split())

    def about(self) -> dict[str, object]:
        return {"kind": "scripted", "answers left": len(self.answers)}
