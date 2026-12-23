"""inference/local.rs: any OpenAI-compatible server on this machine. The default is glimmer
(Muse Glimmer 1.5 30B, served by oMLX at 127.0.0.1:8873). Standard library only.

    POST {base}/chat/completions   the whole prompt as one user message
    POST {base}/tokenize           {"model", "prompt"} → {"count", "max_model_len"}
"""

import json
import urllib.request

from engine.inference import Inference

GLIMMER = "Muse-Glimmer-1.5-30B-oQ4e-q4q8"


def post(url: str, body: dict, timeout: float) -> dict:
    request = urllib.request.Request(url, json.dumps(body).encode(), {"Content-Type": "application/json"})
    with urllib.request.urlopen(request, timeout=timeout) as answer:
        return json.load(answer)


class Local(Inference):
    base: str = "http://127.0.0.1:8873/v1"
    model: str = GLIMMER
    reasoning: str = "low"  # glimmer's reasoning_effort: low, medium, high, xhigh
    max_tokens: int = 4096
    longest: int | None = None  # the model's window, learned from its tokenizer

    def ask(self, prompt: str) -> str:
        body = {
            "model": self.model,
            "messages": [{"role": "user", "content": prompt}],
            "temperature": 0.2,
            "max_tokens": self.max_tokens,
            "chat_template_kwargs": {"reasoning_effort": self.reasoning},
        }
        message = post(f"{self.base}/chat/completions", body, 600)["choices"][0]["message"]
        return message.get("content") or ""

    def count(self, text: str) -> int | None:
        try:
            counted = post(f"{self.base}/tokenize", {"model": self.model, "prompt": text}, 30)
        except OSError:
            return None
        self.longest = counted.get("max_model_len")
        return counted["count"]

    def window(self) -> int | None:
        return self.longest

    def about(self) -> dict[str, object]:
        return {"kind": "local", "base": self.base, "model": self.model, "reasoning": self.reasoning,
                "max_tokens": self.max_tokens}
