"""Gives images and files to the daemon in Rust and the one in Blood, and compares what they keep.

    python attach.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, needs Pillow, takes about a quarter of a minute, and ends with 1 if something differs. A smaller image need
not have the very same pixels, but it has to look the same.
"""
import base64
import io
import json
import os
import random
import subprocess
import sys
import time

from PIL import Image, ImageChops, ImageStat

HERE = os.path.dirname(os.path.abspath(__file__))
source = open(os.path.join(HERE, "agent.py"), encoding="utf-8").read()
space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(source, "agent.py", "exec"), space)
ROOT = space["ROOT"]


def encoded(image, kind, **more):
    file = io.BytesIO()
    image.save(file, kind, **more)
    return file.getvalue()


def drawn(width, height, mode="RGB"):
    """Nothing in it is the same when it is turned or mirrored."""
    image = Image.new("RGBA", (width, height), (30, 90, 200, 255))
    image.paste((220, 40, 30, 255), (0, 0, width // 2, height // 3))
    image.paste((20, 200, 60, 120), (width // 2, height // 2, width - width // 8, height))
    return image.convert(mode)


def noise(width, height, mode="RGB"):
    return Image.frombytes(mode, (width, height), random.Random(1).randbytes(width * height * len(mode)))


def turned(at):
    exif = Image.Exif()
    exif[274] = at
    return encoded(drawn(3000, 1200), "JPEG", exif=exif)


def given():
    small = encoded(drawn(40, 30, "RGBA"), "PNG")
    yield "small.png", small, {}
    yield "small.jpg", encoded(drawn(40, 30), "JPEG"), {}
    yield "small.gif", encoded(drawn(40, 30), "GIF"), {}
    yield "small.webp", encoded(drawn(40, 30, "RGBA"), "WEBP"), {}
    yield "wide.png", encoded(drawn(4000, 1000, "RGBA"), "PNG"), {}
    yield "wide.png", encoded(drawn(4000, 1000, "RGBA"), "PNG"), {"whole": True}
    yield "thin.png", encoded(drawn(5000, 3, "RGB"), "PNG"), {}
    yield "wide.webp", encoded(drawn(3000, 1000, "RGBA"), "WEBP"), {}
    yield "wide.gif", encoded(drawn(3000, 1000), "GIF"), {}
    yield "palette.png", encoded(drawn(3000, 1000).convert("P"), "PNG"), {}
    yield "gray.png", encoded(drawn(3000, 1000).convert("L"), "PNG"), {}
    yield "black and white.png", encoded(drawn(2500, 1000).convert("1"), "PNG"), {}
    for at in range(1, 9):
        yield "turned %d.jpg" % at, turned(at), {}
    yield "turned but whole.jpg", turned(6), {"whole": True}
    yield "noise.png", encoded(noise(1100, 1100, "RGBA"), "PNG"), {}
    yield "noise.jpg", encoded(noise(2600, 1800), "JPEG", quality=70), {}
    yield "photo.jpg", encoded(noise(1500, 1500), "JPEG", quality=98), {}
    yield "cut.png", small[:len(small) // 2], {}
    yield "cut.png", small[:len(small) // 2], {"file": True}
    for file, kind in (("cut.jpg", "JPEG"), ("cut.gif", "GIF"), ("cut.webp", "WEBP")):
        data = encoded(drawn(400, 300), kind)
        yield file, data[:len(data) // 2], {}
    yield "text.txt", b"Not an image", {}
    yield "notes: day 1.txt", b"Not an image", {"file": True}
    yield "../../a\\Grüße. ..", b"", {"file": True, "whole": True}
    yield "x" * 200 + ".txt", bytes(range(256)) * 4000, {"file": True}
    yield "image.png", small, {"file": True}


def look(data):
    image = Image.open(io.BytesIO(data))
    return image.format, image.size, image.convert("RGBA")


def alike(one, other):
    """What makes them differ, or nothing."""
    if one == other:
        return None
    try:
        (kind, size, a), (kind_too, size_too, b) = look(one), look(other)
    except Exception as error:
        return "the bytes differ, %s" % error
    if (kind, size) != (kind_too, size_too):
        return "%s %s and %s %s" % (kind, size, kind_too, size_too)
    far = max(ImageStat.Stat(ImageChops.difference(a, b)).mean)
    return "%.1f apart" % far if far > 6 else None


def windows_reads(data):
    """Whether Windows has a decoder for this image. The daemon in Blood uses it, and Windows Server comes without the one for WebP."""
    script = ("$ErrorActionPreference = 'Stop'; Add-Type -AssemblyName PresentationCore; $s = [IO.MemoryStream]::new([Convert]::FromBase64String([Console]::In.ReadToEnd()));"
              "$f = [Windows.Media.Imaging.BitmapDecoder]::Create($s, 'PreservePixelFormat', 'OnLoad').Frames[0]; $f.CopyPixels([byte[]]::new($f.PixelWidth * $f.PixelHeight * 8), $f.PixelWidth * 8, 0)")
    done = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-Command", script], input=base64.b64encode(data).decode(), capture_output=True, text=True)
    if done.returncode:
        print("Windows cannot read WebP, so it is left out: %s" % " ".join(done.stderr.split())[:300])
    return done.returncode == 0


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    kept, bad = [], 0
    images = list(given())
    if not windows_reads(next(data for file, data, _ in images if file == "small.webp")):
        images = [it for it in images if it[0] not in ("small.webp", "wide.webp")]
    for name, program in (("rust", space["RUST"]), ("blood", space["BLOOD"])):
        d = space["Daemon"](name, program)
        d.begin()
        all, began = [], 0
        for at, (file, data, more) in enumerate(images):
            began -= time.perf_counter()
            d.client.send({"id": 1000 + at, "call": "attach", "name": file, "data": base64.b64encode(data).decode(), **more})
            while (answer := d.client.next()).get("id") != 1000 + at:
                pass
            began += time.perf_counter()
            it, bytes = answer.get("ok", {}).get("attachment"), None
            if it:
                bytes = open(it["path"], "rb").read()
                it["path"] = os.path.relpath(it["path"], d.data)[:12] + os.path.basename(it["path"])[36:]
            answer.pop("id")
            all.append((file, more, answer, bytes))
        d.client.send({"id": 1, "call": "attach", "name": "x", "data": "?"})
        answer = d.client.next()
        all.append(("no base64", {}, "err" in answer, None))
        print("%s took %.0f ms" % (name, began * 1000))
        kept.append(all)
        d.end()
    for one, other in zip(*kept):
        why = "%s and %s" % (json.dumps(one[2]), json.dumps(other[2])) if one[2] != other[2] else one[3] and alike(one[3], other[3])
        if why:
            bad += 1
            print("%s %s: %s" % (one[0][:40], one[1], why))
    print("%d were given, %s" % (len(kept[0]), "%d DIFFER" % bad if bad else "all the same"))
    sys.exit(bad > 0)


if __name__ == "__main__":
    main()
