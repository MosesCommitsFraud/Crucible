"""Draws the pictures of the README and the guide from the made-up scenes of the window, in German.

    cargo build -p crucible-desktop
    python tools/guide_pictures.py [<name> ...]

The program is taken from CARGO_TARGET_DIR or else from `target`. Needs Pillow."""

import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).parent.parent
OUT = ROOT / "docs/images"
SIZE = "1340x840"

# The picture, the scene, and the theme behind it.
PICTURES = {
    "crucible": ("harbor-pill-agents", "carina"),
    "willkommen": ("harbor-welcome", "crucible"),
    "anbieter": ("harbor-providers", "crucible"),
    "threads": ("harbor-rail-icons", "cloudbreaker"),
    "neuer-thread": ("harbor-new", "crucible"),
    "mehrere-modelle": ("several-models", "crucible"),
    "modelle": ("harbor-models", "crucible"),
    "diktieren": ("voice-recording", "aurora"),
    "freigabe": ("harbor-approval", "carina"),
    "frage": ("harbor-question", "carina"),
    "subagenten": ("harbor-subagents", "carina"),
    "aenderungen": ("harbor-diff-split", "crucible"),
    "committen": ("harbor-details-git", "crucible"),
    "pull-requests": ("harbor-pulls-page", "iris"),
    "pull-request": ("harbor-pull-page", "iris"),
    "leitfaden": ("harbor-pull-guide", "crucible"),
    "issue": ("harbor-issue", "crucible"),
    "posteingang": ("inbox", "crucible"),
    "dateien": ("harbor-file", "crucible"),
    "terminal": ("terminal", "crucible"),
    "browser": ("browser", "crucible"),
    "nutzung": ("harbor-usage-limits", "crucible"),
    "umgebungen": ("environments-balance", "crucible"),
    "maschinen": ("hosts", "crucible"),
    "worktrees": ("storage", "crucible"),
    "darstellung": ("harbor-settings", "crucible"),
    "tastenkuerzel": ("harbor-keys", "crucible"),
    "befehle": ("harbor-palette", "crucible"),
    "lizenzen": ("licenses", "crucible"),
}

# One window in four themes, on one picture.
THEMES = ("alpenglow", "aurora", "ember", "cloudbreaker")


def draw(scene: str, theme: str) -> Image.Image:
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    program = target / "debug" / ("crucible-desktop" + (".exe" if os.name == "nt" else ""))
    with tempfile.TemporaryDirectory() as folder:
        png = Path(folder) / "out.png"
        call = [program, "--scene", scene, "--theme", "dark", "--size", SIZE, "--scale", "1.5", "--at", "2.0"]
        call += ["--snap", png]
        # Its own data folder, so that nothing of whoever draws gets into a picture.
        env = {"RUST_MIN_STACK": str(16 << 20)} | os.environ
        env |= {"CRUCIBLE_DEMO_LANGUAGE": "de", "CRUCIBLE_DEMO_THEME": theme, "CRUCIBLE_DATA": folder}
        subprocess.run(call, env=env, check=True, cwd=folder, capture_output=True, timeout=60)
        with Image.open(png) as picture:
            return picture.convert("RGB")


def together() -> Image.Image:
    pictures = [draw("harbor", it) for it in THEMES]
    wide, high = pictures[0].width // 2, pictures[0].height // 2
    both = Image.new("RGB", (wide * 2, high * 2))
    for at, picture in enumerate(pictures):
        both.paste(picture.resize((wide, high), Image.Resampling.LANCZOS), (at % 2 * wide, at // 2 * high))
    return both


def save(name: str) -> str:
    picture = together() if name == "themes" else draw(*PICTURES[name])
    file = OUT / f"{name}.webp"
    picture.save(file, quality=86, method=6)
    return f"{file.name} {file.stat().st_size // 1024} KB"


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    with ThreadPoolExecutor(4) as pool:
        print("\n".join(pool.map(save, sys.argv[1:] or [*PICTURES, "themes"])))
