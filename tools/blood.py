"""Keeps the Blood compiler at one version, the one `tools/versions.toml` names.

    python tools/blood.py newest           says the newest release with a build for Windows, if it is not the one in use
    python tools/blood.py pin <version>    writes this version and its hash down
    python tools/blood.py fetch <folder>   puts the version in use there, after comparing its hash

After `pin`, `blood pkg update` in `blood/` moves `bsqlite` along, which has to come from the same version. The workflow
`blood-update.yml` does all of it. In a workflow, `fetch` also puts the compiler on the PATH of the steps that follow.
"""
import hashlib
import io
import json
import os
import re
import sys
import tomllib
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VERSIONS, LICENSES = ROOT / "tools/versions.toml", ROOT / "tools/licenses.toml"
RELEASES = "https://github.com/anomalyco/blood/releases/download"


def load(url: str, **headers: str) -> bytes:
    with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=300) as answer:
        return answer.read()


def archive(version: str) -> str:
    return f"blood-{version}-windows-x86_64.zip"


def in_use() -> dict:
    return next(it for it in tomllib.loads(VERSIONS.read_text("utf-8"))["tool"] if it["name"] == "blood")


def parts(version: str) -> tuple[int, ...]:
    return tuple(map(int, version.split(".")))


def newest() -> str:
    token = os.environ.get("GH_TOKEN")
    headers = {"Authorization": f"Bearer {token}"} if token else {}
    found = [in_use()["version"]]
    for release in json.loads(load("https://api.github.com/repos/anomalyco/blood/releases?per_page=30", **headers)):
        version = release["tag_name"].removeprefix("v")
        whole = re.fullmatch(r"\d+\.\d+\.\d+", version) and not release["draft"] and not release["prerelease"]
        if whole and any(it["name"] == archive(version) for it in release["assets"]):
            found.append(version)
    best = max(found, key=parts)
    return "" if best == found[0] else best


def replace(file: Path, pattern: str, new: str) -> None:
    text, count = re.subn(pattern, lambda it: it[1] + new, file.read_text("utf-8"))
    if count != 1:
        sys.exit(f"{file.name}: {pattern} is there {count} times and not once")
    file.write_text(text, "utf-8", newline="\n")


def pin(version: str) -> None:
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        sys.exit(f"{version} is not a version")
    sums = load(f"{RELEASES}/v{version}/SHA256SUMS.txt").decode()
    found = re.search(rf"^([0-9a-f]{{64}})  {re.escape(archive(version))}$", sums, re.M)
    if not found:
        sys.exit(f"{version} has no build for Windows")
    ours = r'(\[\[tool\]\]\nname = "blood"\n(?:(?!\[\[tool\]\])[^\n]*\n)*? *'
    replace(VERSIONS, ours + r'version = ")[^"]*', version)
    replace(VERSIONS, ours + r'url = ")[^"]*', f"{RELEASES}/v{version}/{archive(version)}")
    replace(VERSIONS, ours + r'sha256 = ")[^"]*', found[1])
    replace(LICENSES, r'(\[\[work\]\]\nname = "Blood"\nversion = ")[^"]*', version)
    replace(LICENSES, r"(is written in \[Blood\]\(https://github\.com/anomalyco/blood\) )\d+\.\d+\.\d+", version)


def fetch(folder: Path) -> None:
    tool = in_use()
    build = next(it for it in tool["artifact"] if it["platform"] == "x86_64-pc-windows-msvc")
    if folder.exists() and any(folder.iterdir()):
        sys.exit(f"{folder} is not empty")
    data = load(build["url"])
    if hashlib.sha256(data).hexdigest() != build["sha256"]:
        sys.exit(f"{build['url']} is not what tools/versions.toml says")
    with zipfile.ZipFile(io.BytesIO(data)) as packed:
        # The times of the files are lost, so the first check goes through the library of Blood again.
        packed.extractall(folder)
    print(f"Blood {tool['version']} is in {folder}")
    if "GITHUB_PATH" in os.environ:
        with open(os.environ["GITHUB_PATH"], "a", encoding="utf-8") as file:
            file.write(f"{folder.resolve() / 'bin'}\n")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["newest"]:
            print(newest())
        case ["pin", version]:
            pin(version)
        case ["fetch", folder]:
            fetch(Path(folder))
        case _:
            sys.exit(__doc__)
