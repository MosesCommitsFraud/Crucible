//! How a program came to this computer, read from where it is.

use std::path::{Path, PathBuf};

use crucible_agent::process::find;
use crucible_proto::Way;

use crate::programs::Program;
use crate::run::Run;

/// Where a program is: as it is found, and what that leads to.
pub struct Paths {
    pub(crate) found: PathBuf,
    pub(crate) real: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub way: Way,
    /// Updates it.
    pub update: Option<Run>,
    /// The same as a line, or what the user has to run where Crucible cannot.
    pub line: Option<String>,
    /// The folder of npm, or what Homebrew calls it.
    pub(crate) detail: String,
}

/// Forward slashes, lower case.
fn plain(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

impl Paths {
    pub(crate) fn of(found: &Path) -> Self {
        let real = std::fs::canonicalize(found).unwrap_or_else(|_| found.into());
        // Windows writes it in a way that few programs understand.
        let text = real.to_string_lossy();
        let real = text.strip_prefix(r"\\?\").map_or_else(|| real.clone(), PathBuf::from);
        Self { found: found.into(), real }
    }

    pub(crate) fn any(&self, parts: &[&str]) -> bool {
        let paths = [plain(&self.found), plain(&self.real)];
        parts.iter().any(|part| paths.iter().any(|it| it.contains(part)))
    }

    /// The folder that has this in it.
    pub(crate) fn before(&self, part: &str) -> Option<String> {
        [&self.real, &self.found].into_iter().find_map(|it| {
            let path = it.to_string_lossy().replace('\\', "/");
            // Small letters may be longer, and then the place is another one.
            let at = path.to_ascii_lowercase().find(part)?;
            Some(if at == 0 { "/".into() } else { path[..at].to_owned() })
        })
    }

    /// In no other program's packages, where its own update might change the wrong one.
    pub(crate) fn free(&self) -> bool {
        !self.any(&["/node_modules/", "/cellar/", "/caskroom/"])
    }

    /// The folder below which npm keeps the package for everyone.
    fn npm(&self, package: &str) -> Option<PathBuf> {
        if let Some(prefix) = self.before(&format!("/lib/node_modules/{}/", package.to_lowercase())) {
            return Some(prefix.into());
        }
        // On Windows a script beside the packages starts it.
        let folder = self.found.parent()?;
        folder.join("node_modules").join(package).join("package.json").is_file().then(|| folder.into())
    }

    fn volta(&self, package: &str) -> bool {
        let home = self.found.parent().and_then(Path::parent);
        home.is_some_and(|it| it.join("tools/image/packages").join(package).exists())
    }

    /// Whether it is a formula, and its name.
    fn homebrew(&self) -> Option<(bool, String)> {
        let real = self.real.to_string_lossy().into_owned();
        let mut parts = real.split('/').skip_while(|it| !["Cellar", "Caskroom"].contains(it));
        Some((parts.next()? == "Cellar", parts.next()?.to_owned()))
    }
}

/// `installed` is its version.
pub fn look(program: &Program, path: &Path, installed: Option<&str>) -> Found {
    let paths = Paths::of(path);
    let package = (program.package)(installed);
    let [winget, chocolatey, mise] = program.names;
    let by_hand = |way, line: Option<String>| Found { way, update: None, line, detail: String::new() };
    let named = |line: &str, name: Option<&str>| name.map(|it| format!("{line} {it}"));

    // Their own updates end well from in here without changing anything, or need more rights.
    if paths.any(&["/winget/"]) {
        return by_hand(Way::Winget, named("winget upgrade", winget));
    }
    if paths.any(&["/chocolatey/"]) {
        return by_hand(Way::Chocolatey, named("choco upgrade", chocolatey));
    }
    // Which version it keeps to is written in the user's files.
    let node = paths.any(&["/mise/installs/node/"]);
    if !node && paths.any(&["/mise/installs/", "/mise/shims/"]) || paths.real.ends_with("mise") {
        return by_hand(Way::Mise, named("mise upgrade", mise));
    }
    // Nobody can write there.
    if paths.real.starts_with("/nix/store") {
        return by_hand(Way::Nix, None);
    }
    if paths.found.starts_with("/opt/local") {
        return by_hand(Way::MacPorts, None);
    }

    let through = |way, tool: &str, arguments: &[&str]| {
        let shown = Run::new(tool, arguments).shown;
        let update = find(tool).map(|it| Run { shown: shown.clone(), ..Run::new(it, arguments) });
        Found { way, update, line: Some(shown), detail: String::new() }
    };
    if let Some(package) = package {
        let latest = format!("{package}@latest");
        if let Some(home) = paths.before("/.bun/bin/") {
            let found = through(Way::Bun, "bun", &["i", "-g", &latest]);
            // Without it, another folder may be meant.
            let update = found.update.map(|it| it.with("BUN_INSTALL", &format!("{home}/.bun")));
            return Found { update, ..found };
        }
        let pnpm = ["/.local/share/pnpm/", "/library/pnpm/", "/appdata/local/pnpm/", "/pnpm/global/"];
        if paths.any(&pnpm) {
            return through(Way::Pnpm, "pnpm", &["add", "-g", &format!("--allow-build={package}"), &latest]);
        }
        if paths.any(&["/yarn/global/node_modules/", "/yarn/data/global/node_modules/"]) {
            return through(Way::Yarn, "yarn", &["global", "add", &latest]);
        }
        if paths.volta(package) {
            return through(Way::Volta, "volta", &["install", &latest]);
        }
        if let Some(prefix) = paths.npm(package) {
            let folder = prefix.to_string_lossy().into_owned();
            // Later versions of npm would leave out the program itself otherwise.
            let scripts = format!("--allow-scripts={package}");
            let found = through(Way::Npm, "npm", &["install", "-g", "--prefix", &folder, &scripts, &latest]);
            return Found { detail: folder, ..found };
        }
    }
    if let Some((formula, name)) = paths.homebrew() {
        let arguments: &[&str] = if formula { &["upgrade", &name] } else { &["upgrade", "--cask", &name] };
        return Found { detail: name.clone(), ..through(Way::Homebrew, "brew", arguments) };
    }
    match (program.own)(&paths) {
        Some(run) => {
            Found { way: Way::Own, line: Some(run.shown.clone()), update: Some(run), detail: String::new() }
        }
        None => by_hand(Way::Unknown, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program;

    fn way(provider: &str, path: &str) -> (Way, Option<String>) {
        let found = look(program(provider).unwrap(), Path::new(path), Some("2.0.0"));
        (found.way, found.line)
    }

    #[test]
    fn the_place_tells_what_installed_it() {
        for (provider, path, expected, line) in [
            (
                "claude",
                "C:/Users/me/AppData/Local/Microsoft/WinGet/Links/claude.exe",
                Way::Winget,
                Some("winget upgrade Anthropic.ClaudeCode"),
            ),
            (
                "claude",
                "C:/ProgramData/chocolatey/bin/claude.exe",
                Way::Chocolatey,
                Some("choco upgrade claude-code"),
            ),
            ("codex", "/u/a/.local/share/mise/shims/codex", Way::Mise, Some("mise upgrade codex")),
            ("claude", "/u/a/.bun/bin/claude", Way::Bun, Some("bun i -g @anthropic-ai/claude-code@latest")),
            (
                "codex",
                "/u/a/Library/pnpm/codex",
                Way::Pnpm,
                Some("pnpm add -g --allow-build=@openai/codex @openai/codex@latest"),
            ),
            (
                "codex",
                "/opt/homebrew/lib/node_modules/@openai/codex/bin/codex.js",
                Way::Npm,
                Some(
                    "npm install -g --prefix /opt/homebrew --allow-scripts=@openai/codex @openai/codex@latest",
                ),
            ),
            (
                "claude",
                "/opt/homebrew/Caskroom/claude-code/2.0.0/claude",
                Way::Homebrew,
                Some("brew upgrade --cask claude-code"),
            ),
            (
                "fx",
                "/opt/homebrew/Cellar/fx-agent/0.1.0/bin/fx",
                Way::Homebrew,
                Some("brew upgrade fx-agent"),
            ),
            (
                "claude",
                "/u/a/.local/share/claude/versions/2.0.0",
                Way::Own,
                Some("/u/a/.local/share/claude/versions/2.0.0 update"),
            ),
            ("claude", "/u/a/bin/claude", Way::Unknown, None),
            ("fx", "/u/a/.fx/bin/fx", Way::Own, Some("/u/a/.fx/bin/fx upgrade")),
            ("grok", "/u/a/project/node_modules/.bin/grok", Way::Unknown, None),
            ("kiro", "/u/a/.local/bin/kiro-cli", Way::Unknown, None),
            ("pi", "/nix/store/abc-pi/bin/pi", Way::Nix, None),
        ] {
            assert_eq!(way(provider, path), (expected, line.map(str::to_owned)), "{path}");
        }
    }

    #[test]
    fn updates_know_the_folder_they_are_for() {
        let own = |provider: &str, path: &str| {
            look(program(provider).unwrap(), Path::new(path), None).update.unwrap().variables
        };
        let codex = own("codex", "/u/A/.codex/packages/standalone/1/codex");
        assert_eq!(codex, [("CODEX_HOME", Some("/u/A/.codex".into()))]);
        assert_eq!(own("opencode", "/u/A/.opencode/bin/opencode"), [("HOME", Some("/u/A".into()))]);
    }

    #[test]
    fn a_script_beside_its_package_is_from_npm() {
        let folder = tempfile::tempdir().unwrap();
        let package = folder.path().join("node_modules/@openai/codex");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("package.json"), "{}").unwrap();
        let path = folder.path().join("codex.cmd");
        std::fs::write(&path, "").unwrap();
        let found = look(program("codex").unwrap(), &path, None);
        assert_eq!((found.way, Path::new(&found.detail)), (Way::Npm, folder.path()));
        // Another program there is none of its business.
        let other = look(program("claude").unwrap(), &folder.path().join("claude.cmd"), None);
        assert_eq!(other.way, Way::Unknown);
    }

    #[test]
    fn a_launcher_that_updates_is_told_to() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("muse");
        std::fs::write(&path, "#!/bin/sh\n# muse-code/launcher-3\n").unwrap();
        let run = look(program("muse").unwrap(), &path, None).update.unwrap();
        assert!(run.variables.contains(&("MUSE_SYNC_UPDATE", Some("1".into()))));
        std::fs::write(&path, "something else").unwrap();
        assert_eq!(look(program("muse").unwrap(), &path, None).update, None);
    }

    #[test]
    fn a_second_opencode_keeps_to_its_package() {
        let package = program("opencode").unwrap().package;
        assert_eq!(package(Some("1.19.6")), Some("opencode-ai"));
        assert_eq!(package(Some("2.6.6")), Some("@opencode/cli"));
    }
}
