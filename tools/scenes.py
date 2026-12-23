"""Draws the pictures behind the window from photographs: few colours, coarse points, dark at the bottom.

    python tools/scenes.py <folder with the photographs> [<name> ...]

A photograph is called like its picture, such as `iris.jpg`. THIRD_PARTY_NOTICES.md says where each comes from. The
small versions are drawn for every picture there is."""

import sys
from pathlib import Path
from typing import Callable, NamedTuple

import numpy as np
from PIL import Image, ImageFilter

PICTURES = Path(__file__).parent.parent / "ui/theme/assets/scenes"
WIDE, HIGH, STEPS = 768, 480, 11
SMALL = (320, 200)
# How bright the brightest colour may be (relative luminance): that of the sky of Cloudbreaker. A test of the theme
# counts on it.
MOST = 0.33
# How much of the strength of a colour is left, and how strong it is at most (chroma in OKLab). Text lies on them.
STRENGTH, STRONGEST = 0.68, 0.07


class Scene(NamedTuple):
    # From dark to bright.
    colours: str
    # The middle of the part that is taken, by shares of the photograph.
    middle: tuple = (0.5, 0.5)
    # How much of it is taken, where 1 is as much as fits.
    share: float = 1.0
    # What is black and what is brightest, in percentiles, and how the light goes from one to the other.
    reach: tuple = (1, 99.7)
    curve: float = 1.0
    # From this height on it goes over into black, below what is written.
    fade: float = 0.7
    # Other colours for the parts of the photograph that `picks` finds by its red, green and blue.
    others: str = ""
    picks: Callable = lambda r, g, b: r * 0
    # How much is left of what is finer than some points, such as stars, which are restless behind text.
    fine: float = 1.0


SCENES = {
    "alpenglow": Scene(
        "000000 150d14 3a2533 7d4650 c0756c e3a58c", (0.5, 0.42), 0.98, (1, 99.5), 0.95, 0.62,
        "000000 10101a 272a3b 4c5066 7b7f92 a3a6b2", lambda r, g, b: (b - r) * 6 + 0.45,
    ),
    "ember": Scene("000000 160a05 3d1a0a 7a3a12 b9661f dc9a4a", reach=(1, 99.5), curve=1.15, fade=0.72),
    "rose": Scene("000000 170a14 431b38 84395f bd6c7c e0a58c", (0.5, 0.6), reach=(1, 99.5), curve=1.2),
    "iris": Scene(
        "000000 0b0a1c 1f1a45 46307a 8d4f9e cf8fb8", (0.5, 0.42), curve=0.85, fade=0.66, fine=0.5,
        others="000000 090b1e 171c48 2f3a7a 5d66a8 9296c8", picks=lambda r, g, b: (b - r) * 5 + 0.2,
    ),
    "aurora": Scene(
        "000000 0b0c1a 1c1d3a 3a3a63 67658f 9794b4", (0.5, 0.42), fade=0.72,
        others="000000 03150f 0a3a2a 1c6b4b 4a9f74 8ccba0", picks=lambda r, g, b: (g - np.maximum(r, b)) * 5 + 0.15,
    ),
    "grove": Scene("000000 07100b 14271c 2f4f3b 64826d 9caf9f", reach=(1, 99.5), curve=1.3, fade=0.6),
    "carina": Scene(
        "000000 040c1c 0a2247 1b4a80 4a7fb4 8fb4d3", (0.42, 0.4), curve=0.95, fade=0.68, fine=0.55,
        others="000000 150c08 3d2116 7b4a30 b07a55 d0a685", picks=lambda r, g, b: (r - b) * 4 - 0.1,
    ),
    "andromeda": Scene("000000 0c0a1c 231c48 4d3d86 8a78b8 bdb0d4", reach=(5, 99.8), curve=0.8, fade=0.8, fine=0.45),
    "keyhole": Scene(
        "000000 1a0705 4a150e 8a3322 c06a4c dda080", (0.45, 0.45), curve=1.2, fade=0.65,
        others="000000 0a1013 20323a 466570 7a98a0 a5b6b8", picks=lambda r, g, b: (b - r) * 5 + 0.4,
    ),
    "graphite": Scene("000000 0b0b0c 1f2022 45474a 777a7d a0a2a4", (0.5, 0.45), reach=(1, 99.5), curve=0.9),
}


def linear(it):
    return np.where(it <= 0.04045, it / 12.92, ((it + 0.055) / 1.055) ** 2.4)


def gamma(it):
    it = np.clip(it, 0, 1)
    return np.where(it <= 0.0031308, it * 12.92, 1.055 * it ** (1 / 2.4) - 0.055)


TO = np.array([[0.4122214708, 0.5363325363, 0.0514459929], [0.2119034982, 0.6806995451, 0.1073969566],
               [0.0883024619, 0.2817188376, 0.6299787005]])
LAB = np.array([[0.2104542553, 0.7936177850, -0.0040720468], [1.9779984951, -2.4285922050, 0.4505937099],
                [0.0259040371, 0.4072456426, -0.4328608420]])


def ramp(colours):
    """As many colours as there are steps, evenly between the given ones."""
    given = linear(np.array([[int(it[at:at + 2], 16) / 255 for at in (0, 2, 4)] for it in colours.split()]))
    lab = np.cbrt(given @ TO.T) @ LAB.T
    at = np.linspace(0, len(given) - 1, STEPS)
    lab = np.stack([np.interp(at, range(len(given)), lab[:, it]) for it in range(3)], 1)
    strength = np.hypot(lab[:, 1], lab[:, 2])
    lab[:, 1:] *= (np.minimum(strength * STRENGTH, STRONGEST) / np.maximum(strength, 1e-6))[:, None]
    rgb = np.clip((lab @ np.linalg.inv(LAB).T) ** 3 @ np.linalg.inv(TO).T, 0, 1)
    bright = rgb @ [0.2126, 0.7152, 0.0722]
    return gamma(rgb * np.minimum(1, MOST / np.maximum(bright, 1e-6))[:, None])


def bayer(order):
    it = np.zeros((1, 1))
    for _ in range(order):
        it = np.block([[4 * it, 4 * it + 2], [4 * it + 3, 4 * it + 1]])
    return (it + 0.5) / it.size


def draw(photograph, scene):
    (x, y), fade = scene.middle, scene.fade
    it = Image.open(photograph).convert("RGB")
    wide = min(it.width, it.height * WIDE / HIGH) * scene.share
    tall = wide * HIGH / WIDE
    left = np.clip(x * it.width - wide / 2, 0, it.width - wide)
    top = np.clip(y * it.height - tall / 2, 0, it.height - tall)
    it = np.asarray(it.resize((WIDE, HIGH), Image.LANCZOS, (left, top, left + wide, top + tall)), float) / 255
    light = it @ [0.299, 0.587, 0.114]
    dark, bright = np.percentile(light, scene.reach)
    light = np.clip((light - dark) / (bright - dark), 0, 1) ** scene.curve
    if scene.fine < 1:
        smooth = Image.fromarray((light * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(5))
        smooth = np.asarray(smooth, float) / 255
        light = np.clip(smooth + (light - smooth) * scene.fine, 0, 1)
    down = np.clip((np.linspace(0, 1, HIGH) - fade) / (1 - fade), 0, 1)[:, None]
    light = light * (1 - down * down * (3 - 2 * down) * 0.92)
    grid = np.tile(bayer(3), (HIGH // 8, WIDE // 8))
    step = np.clip(np.floor(light * (STEPS - 1) + grid), 0, STEPS - 1).astype(int)
    rows = ramp(scene.colours)
    if scene.others:
        rows = np.concatenate([rows, ramp(scene.others)])
        share = np.clip(scene.picks(*np.moveaxis(it, 2, 0)), 0, 1)
        # Another part of the grid, so that the two do not go together.
        step = step + STEPS * (share > np.roll(grid, (3, 5), (0, 1)))
    out = Image.fromarray(step.astype(np.uint8), "P")
    out.putpalette((rows * 255).round().astype(np.uint8).tobytes())
    return out


def smaller(picture):
    return picture.convert("RGB").resize(SMALL, Image.BOX).quantize(64, dither=Image.Dither.NONE)


if __name__ == "__main__":
    source, *names = sys.argv[1:]
    for name in names or SCENES:
        photograph = next(Path(source).glob(name + ".*"))
        draw(photograph, SCENES[name]).save(PICTURES / f"{name}.png", optimize=True)
    (PICTURES / "small").mkdir(exist_ok=True)
    for picture in PICTURES.glob("*.png"):
        smaller(Image.open(picture)).save(PICTURES / "small" / picture.name, optimize=True)
