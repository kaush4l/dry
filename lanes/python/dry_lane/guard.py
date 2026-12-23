"""Who may call and how much (CONTRACT section 11): Host, Origin and body size, as pure ASGI.

Pure ASGI (not `BaseHTTPMiddleware`) so the event stream is never buffered.
"""

from fastapi.responses import JSONResponse
from starlette.types import ASGIApp, Message, Receive, Scope, Send

from .errors import ApiError

MOST_BODY = 64 * 1024
MOST_CAME_BACK = 8 * 1024 * 1024


def problem(status: int, code: str, message: str) -> JSONResponse:
    return JSONResponse({"error": message, "code": code}, status_code=status)


class Guard:
    def __init__(self, app: ASGIApp, port: int) -> None:
        self.app = app
        self.origins = {f"http://{host}:{p}" for host in ("localhost", "127.0.0.1") for p in (port, 3000)}

    async def __call__(self, scope: Scope, receive: Receive, send: Send) -> None:
        if scope["type"] != "http":
            await self.app(scope, receive, send)
            return
        headers = {key.decode("latin-1").lower(): value.decode("latin-1") for key, value in scope["headers"]}
        host, origin = headers.get("host", ""), headers.get("origin")
        most = MOST_CAME_BACK if scope["path"].endswith("/came-back") else MOST_BODY
        length = headers.get("content-length", "")
        refusal = None
        if host.rsplit(":", 1)[0] not in ("localhost", "127.0.0.1"):
            refusal = problem(
                403, "host_refused", f"The Host `{host}` is not allowed: this server answers localhost only."
            )
        elif origin is not None and origin.lower() not in self.origins:
            refusal = problem(403, "origin_refused", f"The Origin `{origin}` is not allowed.")
        elif length.isdigit() and int(length) > most:  # refused by its length, before a byte is read
            refusal = problem(413, "too_large", f"The body is larger than {most // 1024} KiB.")
        if refusal:
            await refusal(scope, receive, send)
        else:
            await self.app(scope, self.counted(scope, receive, most), send)

    def counted(self, scope: Scope, receive: Receive, most: int) -> Receive:
        """A body sent in chunks has no length to look at: count it as it is read."""
        seen = 0

        async def counting() -> Message:
            nonlocal seen
            message = await receive()
            seen += len(message.get("body", b""))
            if seen > most:
                scope["too_large"] = True
                raise ApiError(413, "too_large", f"The body is larger than {most // 1024} KiB.")
            return message

        return counting
