# 0012: Updates of the app

As of 22 December 2026. Reason: Plan 7.11 and step 9 in [porting.md](../porting.md). So far there were no updates.

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.
- **Open** means: the owner of the repository has to decide or do it.

## What is checked

**Decided** (Plan 7.11): a signed manifest with version, channel, platform and hash. The trust anchor comes with the program. Older offers are refused.

**Derived:**

- The manifest `latest.json` is signed with Ed25519. The signature covers program, channel, running number, version, system, size and SHA-256. The address of the file is not part of it, because the hash decides what counts.
- The public keys are in `apps/desktop/update-keys.txt`. If there is none, this build does not look for updates, and the window shows no button for them. The same applies to developer builds.
- Several keys are allowed. This way one can be replaced: One version additionally brings the new one, later manifests are signed with the new one, and a later version leaves the old one out.
- Every manifest carries a running number. Crucible remembers the highest per channel and refuses every smaller one, even after a restart.
- The download is checked while loading and once more right before it runs. If it does not match, it is deleted.
- Downloads only go over HTTPS, with the system's certificates. Redirects to anything else are refused.
- Checking, downloading and verifying is done by `rune-update`, the part of Rune for updates.

## How it works

**Derived:**

- Crucible looks shortly after the start and then every four hours. It downloads and installs nothing by itself, only at the press of a button. It asks before restarting.
- Channels are "Stable" and "Preview". Whoever switches back from Preview only gets something again when Stable is newer than the preview. Crucible never goes back to an older version.
- On Windows, the setup replaces the program if the setup installed it. An AppImage is replaced by the new one in one step.
- The setup is a small program of its own (`apps/setup`) with the package attached behind it. `cargo xtask pakete` puts it in the place of the program that Rune puts in front. Started by hand, it shows a window in which the logo is cast during the installation. With arguments it works without a window, and that is also how the update calls it from within Crucible.
- A `.deb` stays the business of the package manager. A `.deb`, an unpacked archive and the app for macOS only give notice and open the page of the version.
- Agents and terminals keep running during the update. With an installation from the setup, the daemon therefore runs from a copy with the data, as it already does with the AppImage. The new window replaces it as soon as it has nothing left to do. If one does run from the program's folder, the update stops.
- Crucible updates the daemons of connected computers when connecting, as before. There is no separate step for it.

## How a version is published

**Decided** (23 December 2026): There are packages for Windows, macOS and Linux, built by GitHub Actions. 0.1.0 already looks for updates. The secret key is stored as a secret in GitHub Actions.

**Derived:**

- A version is raised in `Cargo.toml`, and what is new is in `docs/releases/<Version>.md`. Then the tag `v<Version>` on `main` triggers the workflow `release.yml`.
- It builds and tries the packages with `packages.yml` on all three systems. Only when all three are good does it check the hashes, sign `latest.json` and attach everything together to a GitHub release. Until all files are there, it stays a draft.
- Started by hand, it only builds and tries.
- The key is called `CRUCIBLE_UPDATE_SEED` and belongs to the environment `release`. Only tags `v*` get in there. The job that receives it uses no cache from other runs, and what it builds for this does not see the key.
- `rune-update-sign keygen --out <file>` creates a new one. Whoever has the secret part can slip a program into any Crucible, so it never goes into the repository. The owner keeps a copy: If it is lost, no installed version accepts an update anymore.
- The address `releases/latest/download/latest.json` is the Stable channel.

## Open

1. **Preview channel.** It is a release with the tag `preview`, marked as a prerelease, with only `latest.json` attached. No workflow publishes this yet.
2. **Signatures of the systems.** Without a certificate for Windows, SmartScreen warns at the first setup. Without a Developer ID, the app cannot replace itself on macOS.
3. **Expiry.** Plan 7.11 wants manifests that expire. The format of `rune-update` does not know that. Whoever controls the network can therefore hold back an update, but cannot slip in an old or foreign one.
4. **Backup and trial start** of the daemon from Plan 7.11 are still missing.
