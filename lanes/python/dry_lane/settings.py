"""Settings from the environment (CONTRACT section 13)."""

import os
from dataclasses import dataclass
from pathlib import Path

LANE_FOLDER = Path(__file__).resolve().parent.parent  # lanes/python
PORT = 8082


@dataclass(frozen=True)
class Settings:
    port: int
    shared: Path
    state: Path
    model_file: Path
    otlp_endpoint: str | None


def from_environment() -> Settings:
    shared = Path(os.environ.get("LANE_SHARED") or LANE_FOLDER.parent / "shared")
    return Settings(
        port=int(os.environ.get("PORT") or PORT),
        shared=shared,
        state=Path(os.environ.get("LANE_STATE") or LANE_FOLDER / "state"),
        model_file=Path(os.environ.get("DRY_MODEL_FILE") or shared / "models" / "local.md"),
        otlp_endpoint=os.environ.get("OTEL_EXPORTER_OTLP_ENDPOINT") or None,
    )
