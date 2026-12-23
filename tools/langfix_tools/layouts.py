"""Reads the keyboard layout tables that the Rust crates are built from."""

import tomllib
from pathlib import Path

LAYOUT_DIR = Path(__file__).parents[2] / "crates" / "lf-layout" / "layouts"


def load(layout_id: str) -> dict[str, list[str]]:
    """Returns `{key: [plain, shifted]}` for a layout id such as `th-kedmanee`."""
    with (LAYOUT_DIR / f"{layout_id}.toml").open("rb") as f:
        return tomllib.load(f)["keys"]
