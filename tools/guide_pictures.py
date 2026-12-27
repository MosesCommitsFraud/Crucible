"""Draws the pictures of the README and the guide from the made-up scenes of the window, in English.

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

# The picture, the scene, and the theme it is drawn in. Each has a picture behind the window.
PICTURES = {
    "crucible": ("harbor-pill-agents", "cloudbreaker"),
    "welcome": ("harbor-welcome", "alpenglow"),
    "providers": ("harbor-providers", "iris"),
    "threads": ("harbor-rail-icons", "cloudbreaker"),
    "new-thread": ("harbor-new", "aurora"),
    "several-models": ("several-models", "ember"),
    "models": ("harbor-models", "grove"),
    "dictation": ("voice-recording", "aurora"),
    "approval": ("harbor-approval", "alpenglow"),
    "question": ("harbor-question", "iris"),
    "subagents": ("harbor-subagents", "cloudbreaker"),
    "changes": ("harbor-diff-split", "cloudbreaker"),
    "branches": ("harbor-graph", "iris"),
    "commit": ("harbor-details-git", "alpenglow"),
    "pull-requests": ("harbor-pulls-page", "iris"),
    "merge-queue": ("harbor-merge-queue", "cloudbreaker"),
    "live": ("harbor-pulls-graph", "aurora"),
    "pull-request": ("harbor-pull-page", "iris"),
    "review-guide": ("harbor-pull-guide", "rose"),
    "issue": ("harbor-issue", "graphite"),
    "inbox": ("inbox", "aurora"),
    "files": ("harbor-file", "graphite"),
    "terminal": ("terminal", "ember"),
    "browser": ("browser", "alpenglow"),
    "usage": ("harbor-usage-limits", "aurora"),
    "environments": ("environments-balance", "andromeda"),
    "machines": ("hosts", "graphite"),
    "continue-on": ("continue-on", "rose"),
    "worktrees": ("storage", "grove"),
    "appearance": ("harbor-settings", "cloudbreaker"),
    "shortcuts": ("harbor-keys", "iris"),
    "commands": ("harbor-palette", "aurora"),
    "licenses": ("licenses", "graphite"),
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
        env |= {"CRUCIBLE_DEMO_LANGUAGE": "en", "CRUCIBLE_DEMO_THEME": theme, "CRUCIBLE_DATA": folder}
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
