"""`uv run python -m dry_lane`: serve on 127.0.0.1 only."""

import sys

import uvicorn

from .api import create_app
from .settings import from_environment


def main() -> None:
    settings = from_environment()
    try:
        app = create_app(settings)
    except ValueError as broken:  # a wrong engine or model file: one line that says where, no traceback
        sys.exit(f"dry-python did not start: {broken}")
    uvicorn.run(
        app,
        host="127.0.0.1",
        port=settings.port,
        log_level="warning",
        access_log=False,
        # an open events stream never ends by itself: without this, a stop waits for it for ever
        timeout_graceful_shutdown=2,
    )


if __name__ == "__main__":
    main()
