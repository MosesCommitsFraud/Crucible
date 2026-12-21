//! The newest version that an update would bring. Asks the tool that installed the program, or its maker.

use std::path::Path;
use std::process::{Output, Stdio};
use std::time::Duration;

use crucible_agent::process::find;
use crucible_proto::Way;
use serde_json::Value;
use tokio::process::Command;

use crate::programs::Program;
use crate::run::command;
use crate::way::Found;

/// npm needs a while on a slow line.
const PATIENCE: Duration = Duration::from_secs(60);

pub(crate) enum Source {
    /// The package on npm.
    Package,
    /// A page with nothing but the version.
    Text(&'static str),
    /// A page in JSON with the version in this field, after these letters.
    Field(&'static str, &'static str, &'static str),
    Claude,
    Antigravity,
    /// It does not say.
    Nowhere,
}

pub async fn newest(program: &Program, found: &Found, installed: Option<&str>) -> Option<String> {
    let package = (program.package)(installed);
    let version = match (found.way, package) {
        (Way::Npm, Some(package)) => npm(package, &found.detail, installed?).await,
        (Way::Pnpm, Some(package)) => pnpm(package, installed?).await,
        (Way::Homebrew, _) => brew(&found.detail).await,
        // It is only there from its own maker, or nobody knows where from.
        (Way::Own | Way::Unknown, _) => published(program, package).await,
        (_, Some(package)) => registry(package).await,
        (..) => published(program, None).await,
    };
    version.filter(|it| crate::newer(it, "0.0.0"))
}

async fn published(program: &Program, package: Option<&str>) -> Option<String> {
    match program.source {
        Source::Package => registry(package?).await,
        Source::Text(page) => fetch(page).await.map(|it| it.trim().trim_start_matches('v').to_owned()),
        Source::Field(page, field, before) => field_of(&fetch(page).await?, field, before),
        Source::Claude => {
            let home = std::env::home_dir()?;
            let folder =
                std::env::var_os("CLAUDE_CONFIG_DIR").map_or_else(|| home.join(".claude"), Into::into);
            let channel = channel(&folder.join("settings.json"));
            let page = format!("https://downloads.claude.ai/claude-code-releases/{channel}");
            fetch(&page).await.map(|it| it.trim().to_owned())
        }
        Source::Antigravity => {
            let system = std::env::consts::OS.replace("macos", "darwin");
            let kind = if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64" };
            let musl = if cfg!(target_env = "musl") { "_musl" } else { "" };
            let pages = "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests";
            field_of(&fetch(&format!("{pages}/{system}_{kind}{musl}.json")).await?, "version", "")
        }
        Source::Nowhere => None,
    }
}

/// The user may have chosen the slower one.
fn channel(settings: &Path) -> &'static str {
    let settings: Value = std::fs::read_to_string(settings)
        .ok()
        .and_then(|it| serde_json::from_str(&it).ok())
        .unwrap_or_default();
    if settings["autoUpdatesChannel"] == "stable" { "stable" } else { "latest" }
}

async fn registry(package: &str) -> Option<String> {
    field_of(&fetch(&format!("https://registry.npmjs.org/{package}/latest")).await?, "version", "")
}

fn field_of(page: &str, field: &str, before: &str) -> Option<String> {
    let page: Value = serde_json::from_str(page).ok()?;
    page[field].as_str()?.strip_prefix(before).map(str::to_owned)
}

async fn fetch(page: &str) -> Option<String> {
    let arguments = ["--fail", "--silent", "--location", "--max-time", "8", page];
    let output = ask("curl", &arguments).await?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Unlike the registry, it minds what the user set about new versions.
async fn npm(package: &str, folder: &str, installed: &str) -> Option<String> {
    let output = ask("npm", &["outdated", "-g", "--prefix", folder, "--json", package]).await?;
    outdated(&String::from_utf8_lossy(&output.stdout), package, installed)
}

async fn pnpm(package: &str, installed: &str) -> Option<String> {
    let arguments = ["outdated", "-g", "--reporter=silent", "--format", "json", package];
    let output = ask("pnpm", &arguments).await?;
    outdated(&String::from_utf8_lossy(&output.stdout), package, installed)
}

/// Both list only what is not the newest.
fn outdated(list: &str, package: &str, installed: &str) -> Option<String> {
    let list: Value = serde_json::from_str(list).ok()?;
    let list = list.as_object()?;
    if list.contains_key("error") {
        return None;
    }
    let Some(entry) = list.get(package) else { return Some(installed.into()) };
    let entry = entry.get(0).unwrap_or(entry);
    entry["latest"].as_str().map(str::to_owned)
}

async fn brew(name: &str) -> Option<String> {
    // It knows of nothing newer than its last update, which an upgrade does first.
    ask("brew", &["update", "--auto-update"]).await;
    let output = ask("brew", &["info", "--json=v2", name]).await?;
    brewed(&String::from_utf8_lossy(&output.stdout))
}

fn brewed(info: &str) -> Option<String> {
    let info: Value = serde_json::from_str(info).ok()?;
    let version =
        info["formulae"][0]["versions"]["stable"].as_str().or(info["casks"][0]["version"].as_str())?;
    version.split(',').next().map(str::to_owned)
}

async fn ask(tool: &str, arguments: &[&str]) -> Option<Output> {
    let mut command: Command = command(&find(tool)?).into();
    command.args(arguments).stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    command.current_dir(std::env::temp_dir());
    tokio::time::timeout(PATIENCE, command.output()).await.ok()?.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_managers_only_name_what_is_old() {
        let list = r#"{"@openai/codex":{"current":"0.1.0","latest":"0.2.0"}}"#;
        assert_eq!(outdated(list, "@openai/codex", "0.1.0").as_deref(), Some("0.2.0"));
        let nested = r#"{"@openai/codex":[{"latest":"0.3.0"},{"latest":"0.3.0"}]}"#;
        assert_eq!(outdated(nested, "@openai/codex", "0.1.0").as_deref(), Some("0.3.0"));
        assert_eq!(outdated("{}", "@openai/codex", "0.1.0").as_deref(), Some("0.1.0"));
        assert_eq!(outdated(r#"{"error":{"code":"ENOTFOUND"}}"#, "@openai/codex", "0.1.0"), None);
        assert_eq!(outdated("", "@openai/codex", "0.1.0"), None);
    }

    #[test]
    fn makers_say_it_each_in_their_way() {
        assert_eq!(
            field_of(r#"{"tag_name":"rust-v0.180.0"}"#, "tag_name", "rust-v").as_deref(),
            Some("0.180.0")
        );
        assert_eq!(field_of(r#"{"tag_name":"other"}"#, "tag_name", "rust-v"), None);
        let formula = r#"{"formulae":[{"versions":{"stable":"1.2.3"}}],"casks":[]}"#;
        assert_eq!(brewed(formula).as_deref(), Some("1.2.3"));
        assert_eq!(brewed(r#"{"formulae":[],"casks":[{"version":"2.0.1,abc"}]}"#).as_deref(), Some("2.0.1"));
    }

    #[test]
    fn claude_keeps_to_the_channel_of_the_user() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("settings.json");
        assert_eq!(channel(&file), "latest");
        std::fs::write(&file, r#"{"autoUpdatesChannel":"stable"}"#).unwrap();
        assert_eq!(channel(&file), "stable");
    }
}
