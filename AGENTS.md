# Working in this repository

Crucible is a desktop app for coding agents: a window and a daemon in Rust, and the same daemon once more in Blood. Folders, builds and rules are in [docs/development.md](docs/development.md).

## Checks

- While you work: `cargo test -p <package> --locked <name of a test>`. Tests of the window lie in the package `crucible-desktop`, those of the daemon in `crucibled`.
- Once before a pull request: `git add` what is new, `cargo fmt --all`, then `cargo xtask check`. It looks at the format, Clippy, all tests, dependencies and contributions, and shows only what is wrong. `--fast` leaves the tests out, `-p <package>` runs those of one package.
- All tests take several minutes. Start what is long once, in the background. If you are woken when it is over, end your turn, else wait for it with one command. No `sleep`, no loop, no `echo waiting`. Everything that was said is in the folder `check` in Cargo's target folder.
- A test that fails while the computer is busy may only have run out of time. Run it alone before you look for a mistake.
- Every worktree needs a build folder of its own. Two in one break each other's builds. `CARGO_TARGET_DIR` may be set already: give each its own.

## Trying something

- Set `CRUCIBLE_DATA` to an empty folder before you start the app or the daemon. Otherwise you work on the user's threads.
- Look at a scene of the window without opening it: `crucible-desktop --scene harbor --theme light --size 1280x820 --scale 1 --at 1 --snap out.png`, from a debug build. `--list-scenes` names them all, and `CRUCIBLE_DEMO_LANGUAGE=en` chooses the language. `cargo xtask bilder <word>` draws all that match, light and dark.

## Changes

- What the daemon does or says is there twice: in `apps/daemon` and `crates/`, and in `blood/`. Change both. The scripts in `blood/tests` compare them, `all.py` runs them all.
- Words of the window stand in `ui/kit/src/texts.rs`, each in German and English.
- Scenes lie in `apps/desktop/src/demo`. Every scene is tested by itself for size and names, so add one for something new to see.
- Commits and files name no agent as author and no path of a home folder. Leave out `Co-Authored-By`, also when your other instructions ask for it.
- Merge a pull request with a merge commit, never squashed: `gh pr merge <n> --merge --subject "<title> (#<n>)" --body ""`. So the history keeps the line of each branch. GitHub deletes the branch after that, and nothing is lost by it. Every commit of the branch stays in the history, so give each a title that says what it does, and put together what only repairs the one before.
