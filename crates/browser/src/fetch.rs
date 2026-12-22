//! A Chromium for a computer that has none: Google's Chrome for Testing in its form without a window, of one version
//! and checked against its hash before it is unpacked. Only when the user asks for it.
//!
//! Downloading and unpacking use the programs of the system: `curl`, and `tar` or `unzip`. Windows 10 and later and
//! macOS have them; most Linux systems too.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use tokio::process::Command;

/// The version all computers get. A newer one comes with a new version of Crucible.
pub const VERSION: &str = "159.0.8154.112";

/// The build for each system, as Chrome for Testing names it, and the SHA-256 of its archive. Google publishes no
/// hashes: these were computed from the downloads, whose MD5 agreed with what Google's storage reports.
const BUILDS: [(&str, &str, &str, &str); 4] = [
    ("windows", "x86_64", "win64", "7ad3b156ffc0c19e6cb6ecb2767c00b4d97496425d1792688e1a98bed58e8ccd"),
    ("macos", "aarch64", "mac-arm64", "8f64b835cbc04ab0a6f6cf014fcf5b1acd97bc386045e96d5e3d8fddc9714a54"),
    ("macos", "x86_64", "mac-x64", "07deeee4d25bd2e561f7c5c215dd777e0d691f2088956f73d473323a8d3075a8"),
    ("linux", "x86_64", "linux64", "698e182d4e1144476a76e1453057a7cd8b4a5532270ff8813942df620b02a802"),
];

/// The build for this computer and its hash, if there is one.
fn build() -> Option<(&'static str, &'static str)> {
    BUILDS
        .iter()
        .find(|(os, arch, _, _)| *os == std::env::consts::OS && *arch == std::env::consts::ARCH)
        .map(|(_, _, platform, sha256)| (*platform, *sha256))
}

/// Whether one can be downloaded for this computer.
pub fn offered() -> bool {
    build().is_some_and(|(_, sha256)| !sha256.is_empty())
}

fn url(platform: &str) -> String {
    format!(
        "https://storage.googleapis.com/chrome-for-testing-public/{VERSION}/{platform}/chrome-headless-shell-{platform}.zip"
    )
}

/// Where the program is in the archive.
fn inside(platform: &str) -> PathBuf {
    let name = if cfg!(windows) { "chrome-headless-shell.exe" } else { "chrome-headless-shell" };
    Path::new(&format!("chrome-headless-shell-{platform}")).join(name)
}

/// Where the program lands below `folder`.
fn program(folder: &Path, platform: &str) -> PathBuf {
    folder.join(VERSION).join(inside(platform))
}

/// The one downloaded into `folder` before, if it is there.
pub fn installed(folder: &Path) -> Option<PathBuf> {
    let (platform, _) = build()?;
    Some(program(folder, platform)).filter(|it| it.is_file())
}

/// Downloads, checks and unpacks it into `folder`, unless it is there already. Gives the program.
pub async fn fetch(folder: &Path) -> Result<PathBuf> {
    if let Some(program) = installed(folder) {
        return Ok(program);
    }
    let Some((platform, sha256)) = build().filter(|(_, sha256)| !sha256.is_empty()) else {
        bail!("there is no Chromium to download for {} on {}", std::env::consts::OS, std::env::consts::ARCH);
    };
    std::fs::create_dir_all(folder)?;
    // Half a download or half an archive never looks like the program.
    let part = tempfile::tempdir_in(folder)?;
    let archive = part.path().join("chromium.zip");
    let fetched = Command::new("curl")
        .args(["--fail", "--location", "--silent", "--show-error", "--retry", "2", "--output"])
        .arg(&archive)
        .arg(url(platform))
        .output()
        .await
        .context("curl is needed to download Chromium")?;
    if !fetched.status.success() {
        bail!("the download failed: {}", String::from_utf8_lossy(&fetched.stderr).trim());
    }
    let checked = archive.clone();
    let found = tokio::task::spawn_blocking(move || hash(&checked)).await??;
    if found != sha256 {
        bail!("the download is not the one expected: its SHA-256 is {found}");
    }
    let unpacked = part.path().join("unpacked");
    std::fs::create_dir_all(&unpacked)?;
    unpack(&archive, &unpacked).await?;
    let made = unpacked.join(inside(platform));
    if !made.is_file() {
        bail!("the archive holds no {}", made.display());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&made, std::fs::Permissions::from_mode(0o755))?;
    }
    let target = folder.join(VERSION);
    if target.exists() {
        std::fs::remove_dir_all(&target)?;
    }
    std::fs::rename(&unpacked, &target)?;
    installed(folder).context("Chromium is not where it was unpacked")
}

/// The SHA-256 of a file, in small letters.
pub fn hash(file: &Path) -> Result<String> {
    use std::io::Read;
    let (mut hasher, mut file, mut chunk) = (Sha256::new(), std::fs::File::open(file)?, vec![0; 1 << 16]);
    loop {
        let read = file.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
    }
    Ok(hasher.finalize().iter().map(|it| format!("{it:02x}")).collect())
}

/// Unpacks an archive, which has to be called after what it is.
pub async fn unpack(archive: &Path, into: &Path) -> Result<()> {
    // The `tar` of Windows and macOS reads zip archives; GNU tar does not.
    let zip = archive.extension().is_some_and(|it| it == "zip");
    let tries: Vec<(&str, Vec<std::ffi::OsString>)> = if zip && cfg!(target_os = "linux") {
        vec![
            ("unzip", vec!["-q".into(), archive.into(), "-d".into(), into.into()]),
            ("python3", vec!["-m".into(), "zipfile".into(), "-e".into(), archive.into(), into.into()]),
        ]
    } else {
        vec![("tar", vec!["-xf".into(), archive.into(), "-C".into(), into.into()])]
    };
    let mut said = Vec::new();
    for (program, arguments) in tries {
        match Command::new(program).args(&arguments).output().await {
            Ok(done) if done.status.success() => return Ok(()),
            Ok(done) => said.push(format!("{program}: {}", String::from_utf8_lossy(&done.stderr).trim())),
            Err(error) => said.push(format!("{program}: {error}")),
        }
    }
    bail!("the archive could not be unpacked ({})", said.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_known_by_its_hash() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("abc");
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(hash(&file).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn what_was_downloaded_is_found_only_where_it_belongs() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(installed(folder.path()), None);
        let Some((platform, _)) = build() else { return };
        let program = program(folder.path(), platform);
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, b"").unwrap();
        assert_eq!(installed(folder.path()), Some(program));
    }

    #[test]
    fn every_build_has_its_hash() {
        for (_, _, platform, sha256) in BUILDS {
            assert!(sha256.len() == 64 && sha256.bytes().all(|it| it.is_ascii_hexdigit()), "{platform}");
        }
    }

    /// Downloads about 130 MB: `cargo test -p crucible-browser -- --ignored fetched`.
    #[tokio::test]
    #[ignore = "downloads Chromium"]
    async fn a_fetched_chromium_starts_and_shows_a_page() {
        let folder = tempfile::tempdir().unwrap();
        let program = fetch(folder.path()).await.unwrap();
        assert_eq!(fetch(folder.path()).await.unwrap(), program);
        let browser = crate::Browser::launch_in(&program, 1.0, None).await.unwrap();
        let made =
            browser.call(None, "Target.createTarget", serde_json::json!({ "url": "about:blank" })).await;
        assert!(made.unwrap()["targetId"].is_string());
        browser.close().await;
    }
}
