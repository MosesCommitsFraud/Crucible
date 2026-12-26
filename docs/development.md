# Development

## Build

You need [Rust through rustup](https://rustup.rs) and at least one [agent](guide/agents.md). The repository picks the right Rust version itself. On Linux you also need `libasound2-dev`.

```sh
git clone https://github.com/MosesCommitsFraud/Crucible.git
cd Crucible
cargo build
./target/debug/crucible-desktop
```

`cargo build` builds the app, the daemon and the command line together. The app starts the daemon that lies in the same folder. The first build takes several minutes.

Set the environment variable `CRUCIBLE_DATA` to use another data folder. That way you can try something without touching your own threads.

## Layout

| Folder | What is in it |
|---|---|
| `apps/` | the window, the daemon, the command line and the Windows setup |
| `crates/` | protocol, rules, storage, connection and the adapters for the agents |
| `ui/` | theme, shared parts and the views, built with [Rune](https://github.com/anomalyco/rune) |
| `blood/` | the second version of the daemon, see [Blood](blood.md) |
| `xtask/` | checks, pictures and packages |
| `tools/` | tool versions and small scripts |
| `design/` | logo, icons and earlier designs |

## Before a pull request

```sh
cargo fmt --all
cargo xtask check
```

It looks at the format, runs Clippy and all tests, and checks dependencies and contributions. What is fine takes one line. Of what is wrong you see only that part, and everything that was said is in the folder `check` in Cargo's target folder. While you work, `--fast` leaves the tests out, and `cargo xtask check -p crucible-git` runs only the tests of one package.

These are the single steps:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo xtask deps verify
cargo xtask beitraege
```

`python tools/evals/run.py` measures how well an agent does in this repository, for changes to `AGENTS.md`. It uses your plan, see [its page](../tools/evals/README.md).

CI builds and tests on Windows, Linux and macOS. The tests use no quota. Checks with a real model are marked `ignored` and only run by hand.

Commits never name an agent as author or co-author. `cargo xtask beitraege` checks this and also finds paths from your home folder.

Write documents, commit messages and pull requests in English.

## When the look changes

`cargo xtask bilder` draws every scene of the window in light and dark on one page, `bilder/index.html` in Cargo's target folder. Add a word, such as `cargo xtask bilder settings`, to draw only the scenes that match.

The pictures in the README and the guide come from the same scenes. This draws them again:

```sh
cargo build -p crucible-desktop
python tools/guide_pictures.py
```

Give names to draw only some of them, such as `python tools/guide_pictures.py usage themes`. The script needs [Pillow](https://pypi.org/project/pillow/). The pictures always show English and a theme with a picture behind the window.

## Packages

`cargo xtask pakete` builds a package for the system you run it on: a setup for Windows, an AppImage and a `.deb` for Linux, or an app for macOS. [0012](decisions/0012-updates.md) explains how a version is released.

On Windows, `cargo run -p crucible-setup` shows the setup window and only pretends to install.

## New dependencies and other people's work

`deny.toml` says which licenses libraries may have. When you take over code, icons, fonts or pictures, add their source and license to [tools/licenses.toml](../tools/licenses.toml).

During the build, `crates/licenses` collects all license texts from that file and from the libraries in `Cargo.lock`. The app shows them under Settings › About › Open source licenses. There is no separate file with notices. If a library comes without a license text, the build stops and names it. Then its repository gets a `[[library]]` entry in the same file. `cargo xtask deps verify` checks this for all three systems.
