//! What is known about each program.

use std::path::Path;

use crucible_agent::process::find;

use crate::newest::Source;
use crate::run::Run;
use crate::way::Paths;

pub struct Program {
    /// The provider it belongs to.
    pub provider: &'static str,
    pub name: &'static str,
    pub command: &'static str,
    /// Its package on npm.
    pub(crate) package: fn(installed: Option<&str>) -> Option<&'static str>,
    /// Whether it came from its own installer, and how it updates itself then.
    pub(crate) own: fn(&Paths) -> Option<Run>,
    /// Where it says which version its own update brings.
    pub(crate) source: Source,
    /// Its names at WinGet, Chocolatey and mise.
    pub(crate) names: [Option<&'static str>; 3],
    /// The script of its maker that installs it, for Windows and for the others.
    pub(crate) script: Option<[&'static str; 2]>,
}

pub fn program(provider: &str) -> Option<&'static Program> {
    PROGRAMS.iter().find(|it| it.provider == provider)
}

impl Program {
    /// Installs it with the script of its maker, which needs neither Node nor more rights.
    pub fn install(&self) -> Option<Run> {
        let [windows, others] = self.script?;
        let run = if cfg!(windows) {
            let arguments =
                ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", windows];
            Run::new(find("powershell")?, &arguments)
        } else {
            Run::new("/bin/sh", &["-c", others])
        };
        Some(Run { shown: if cfg!(windows) { windows } else { others }.into(), ..run })
    }
}

pub static PROGRAMS: [Program; 9] = [
    Program {
        provider: "claude",
        name: "Claude Code",
        command: "claude",
        package: |_| Some("@anthropic-ai/claude-code"),
        own: |paths| {
            // Elsewhere, a plain file in `~/.local/bin` is someone's wrapper.
            let places = ["/.local/bin/claude.exe", "/.local/share/claude/", "/claude/versions/"];
            paths.any(&places).then(|| Run::new(&paths.found, &["update"]))
        },
        source: Source::Claude,
        names: [Some("Anthropic.ClaudeCode"), Some("claude-code"), Some("claude")],
        script: Some([
            "irm https://claude.ai/install.ps1 | iex",
            "curl -fsSL https://claude.ai/install.sh | bash",
        ]),
    },
    Program {
        provider: "codex",
        name: "Codex",
        command: "codex",
        package: |_| Some("@openai/codex"),
        own: |paths| {
            let inside = "/packages/standalone/";
            // It looks for itself below this folder, whichever login is used.
            let home = paths.before(inside)?;
            Some(Run::new(&paths.found, &["update"]).with("CODEX_HOME", &home))
        },
        source: Source::Field("https://releases.openai.com/codex/channels/latest", "tag_name", "rust-v"),
        names: [Some("OpenAI.Codex"), Some("codex"), Some("codex")],
        script: Some([
            "$env:CODEX_NON_INTERACTIVE='1'; irm https://chatgpt.com/codex/install.ps1 | iex",
            "curl -fsSL https://chatgpt.com/codex/install.sh | CODEX_NON_INTERACTIVE=1 sh",
        ]),
    },
    Program {
        provider: "opencode",
        name: "OpenCode",
        command: "opencode",
        // The second version is another package. Going there changes the user's data, which is theirs to decide.
        package: |installed| {
            let old = installed.is_some_and(|it| it.starts_with("0.") || it.starts_with("1."));
            Some(if old { "opencode-ai" } else { "@opencode/cli" })
        },
        own: |paths| {
            let home = paths.before("/.opencode/bin/")?;
            Some(Run::new(&paths.found, &["upgrade", "--method", "curl"]).with("HOME", &home))
        },
        source: Source::Package,
        names: [Some("SST.opencode"), Some("opencode"), Some("opencode")],
        script: None,
    },
    Program {
        provider: "antigravity",
        name: "Antigravity",
        command: "agy",
        package: |_| None,
        own: |paths| {
            let own = paths.any(&["/appdata/local/agy/bin/agy.exe"])
                || !cfg!(windows) && paths.any(&["/.local/bin/agy"]) && !script(&paths.real);
            own.then(|| Run::new(&paths.found, &["update"]).without("AGY_CLI_DISABLE_AUTO_UPDATE"))
        },
        source: Source::Antigravity,
        names: [None; 3],
        script: Some([
            "irm https://antigravity.google/cli/install.ps1 | iex",
            "curl -fsSL https://antigravity.google/cli/install.sh | bash",
        ]),
    },
    Program {
        provider: "fx",
        name: "fx",
        command: "fx",
        package: |_| None,
        own: |paths| paths.free().then(|| Run::new(&paths.found, &["upgrade"])),
        source: Source::Text("https://releases.fx.sh/latest.txt"),
        names: [None; 3],
        script: None,
    },
    Program {
        provider: "grok",
        name: "Grok Build",
        command: "grok",
        package: |_| Some("@xai-official/grok"),
        own: |paths| {
            // Set if npx started the daemon, and then it would update another way.
            let run = Run::new(&paths.found, &["update"]).without("npm_config_user_agent");
            paths.free().then_some(run)
        },
        source: Source::Package,
        names: [None, None, Some("grok")],
        script: None,
    },
    Program {
        provider: "kiro",
        name: "Kiro",
        command: "kiro-cli",
        package: |_| None,
        // It updates itself as it likes, and cannot be told to.
        own: |_| None,
        source: Source::Nowhere,
        names: [None; 3],
        script: None,
    },
    Program {
        provider: "muse",
        name: "Muse Code",
        command: "muse",
        package: |_| None,
        own: |paths| {
            // Its launcher brings the newest one each time it is told to look, which it otherwise does at night.
            let launcher = small(&paths.real).is_some_and(|it| it.contains("muse-code/launcher-"));
            let run = Run::new(&paths.found, &["--version"]);
            let run = run.with("MUSE_SYNC_UPDATE", "1").with("MUSE_NO_AUTO_UPDATE", "0");
            launcher.then(|| run.with("MUSE_UPDATE_INTERVAL_SECONDS", "0"))
        },
        source: Source::Field("https://api.meta.ai/muse-code/channels/muse-stable", "version", ""),
        names: [None, None, Some("muse")],
        script: None,
    },
    Program {
        provider: "pi",
        name: "Pi",
        command: "pi",
        package: |_| Some("@earendil-works/pi-coding-agent"),
        own: |paths| {
            // As a single file it refuses to update itself. These come with this folder.
            let single = paths.real.parent().is_some_and(|it| it.join("export-html").exists());
            (paths.free() && !single).then(|| Run::new(&paths.found, &["update", "--self"]))
        },
        source: Source::Package,
        names: [None, None, Some("pi")],
        script: None,
    },
];

/// The text of a script, which is never large.
fn small(file: &Path) -> Option<String> {
    let size = std::fs::metadata(file).ok()?.len();
    if size > 128 * 1024 { None } else { std::fs::read_to_string(file).ok() }
}

fn script(file: &Path) -> bool {
    small(file).is_some_and(|it| it.starts_with("#!"))
}
