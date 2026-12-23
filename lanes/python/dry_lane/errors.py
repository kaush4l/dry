"""What the API answers when something cannot be done: always a `Problem` (CONTRACT section 11)."""


class ApiError(Exception):
    def __init__(self, status: int, code: str, message: str) -> None:
        super().__init__(message)
        self.status, self.code, self.message = status, code, message


def bad_request(message: str) -> ApiError:
    return ApiError(400, "bad_request", message)


def not_found(message: str) -> ApiError:
    return ApiError(404, "not_found", message)


def not_now(message: str) -> ApiError:
    return ApiError(409, "not_now", message)


def stale(message: str = "That question is no longer the one waiting.") -> ApiError:
    return ApiError(409, "stale", message)


class ModelFailure(Exception):
    """The model could not be asked, or its answer cannot be used. The message is the sentence the person reads."""


UNFINISHED = "The model's answer ended before it was finished."


def cut_off(limit_keys: str) -> ModelFailure:
    """The answer hit the limit (CONTRACT section 16.1). `limit_keys` is the API's, already in backticks."""
    return ModelFailure(
        f"The model's answer was cut off: it passed the endpoint's answer limit. Raise {limit_keys} in the endpoint's file."
    )
