//! Files of this computer that are in no project, once the user follows a link to one. The window reads them itself,
//! as it does with pictures. No daemon gives them away, so agents and other computers do not get at them.

use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::time::UNIX_EPOCH;

use crucible_proto::{Content, Failure, FailureKind, Reason};

use crate::reason::own;

/// As much as the daemon reads of a file of a project.
const LARGEST: u64 = 2 * 1024 * 1024;

/// Whether it is on another computer or a device. To ask for one of those may sign in to a stranger's server.
fn is_shared(path: &str) -> bool {
    path.replace('\\', "/").starts_with("//")
}

pub fn is_there(path: &str) -> bool {
    !is_shared(path) && Path::new(path).exists()
}

pub fn read(path: &str) -> Result<Content, Failure> {
    if is_shared(path) {
        return Err(Reason::OutsideProject.into());
    }
    let known = fs::metadata(path).map_err(|it| gone(&it))?;
    if known.is_dir() {
        return Err(Reason::IsFolder.into());
    }
    // Something else may never come to an end.
    if !known.is_file() {
        return Err(Failure::new(FailureKind::Invalid, "this is no file that can be read"));
    }
    let large = |known: &fs::Metadata| {
        let changed = known.modified().ok().and_then(|it| it.duration_since(UNIX_EPOCH).ok());
        let version = format!("{}-{}", known.len(), changed.unwrap_or_default().as_nanos());
        Content::Large { bytes: known.len(), version }
    };
    if known.len() > LARGEST {
        return Ok(large(&known));
    }
    let mut bytes = Vec::new();
    let file = fs::File::open(path).map_err(|it| gone(&it))?;
    // It may grow meanwhile.
    file.take(LARGEST + 1).read_to_end(&mut bytes).map_err(|it| gone(&it))?;
    if bytes.len() as u64 > LARGEST {
        return Ok(large(&fs::metadata(path).map_err(|it| gone(&it))?));
    }
    let mut hasher = std::hash::DefaultHasher::new();
    bytes.hash(&mut hasher);
    let (size, version) = (bytes.len() as u64, format!("{}-{:x}", bytes.len(), hasher.finish()));
    Ok(match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => Content::Text { text, version },
        _ => Content::Binary { bytes: size, version },
    })
}

fn gone(error: &std::io::Error) -> Failure {
    match error.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => Reason::NoFile.into(),
        _ => own(error),
    }
}

/// The path in the folder `root` of a file that is in there after all, if a link leads to one of both.
pub fn led_in(root: &str, path: &str) -> Option<String> {
    if is_shared(path) {
        return None;
    }
    let (root, path) = (fs::canonicalize(root).ok()?, fs::canonicalize(path).ok()?);
    Some(path.strip_prefix(root).ok()?.to_str()?.replace(std::path::MAIN_SEPARATOR, "/"))
}

/// What `path` is called in the folder `root`, or its whole path if it leads out of there, always with `/`. The
/// folder may be on another computer, whose signs between folders are others than here. Nothing is looked up.
pub fn placed(root: &str, home: Option<&Path>, path: &str) -> String {
    // Only on Windows a backslash is no part of a name, and names are the same however they are capitalized.
    let windows = root.contains('\\') || root.get(1..2) == Some(":");
    let plain = |it: &str| if windows { it.replace('\\', "/") } else { it.to_owned() };
    let mut path = plain(path);
    if let Some(rest) = path.strip_prefix("~/") {
        // Nobody here knows where that is on another computer.
        let Some(home) = home else { return path };
        path = format!("{}/{rest}", plain(&home.to_string_lossy()));
    }
    if windows && let Some(rest) = path.strip_prefix('/') {
        let bytes = rest.as_bytes();
        let letter = bytes.first().is_some_and(u8::is_ascii_alphabetic);
        match (letter, bytes.get(1), bytes.get(2)) {
            // As in an address of a file: `/C:/a`.
            (true, Some(b':'), _) => path = rest.to_owned(),
            // As Git Bash writes it: `/c/a`.
            (true, Some(b'/'), Some(_)) => path = format!("{}:{}", rest[..1].to_uppercase(), &rest[1..]),
            _ => {}
        }
    }
    let whole = path.starts_with('/') || (windows && path.get(1..2) == Some(":"));
    let path = straight(&if whole { path } else { format!("{}/{path}", plain(root)) });
    let root = straight(&plain(root));
    let root = root.trim_end_matches('/');
    let same = |it: &str| if windows { it.to_lowercase() == root.to_lowercase() } else { it == root };
    match path.get(..root.len()).filter(|it| same(it)).map(|_| &path[root.len()..]) {
        Some("") => String::new(),
        Some(rest) if rest.starts_with('/') => rest[1..].to_owned(),
        _ => path,
    }
}

/// A whole path without steps back.
fn straight(path: &str) -> String {
    let start = if path.starts_with("//") {
        "//"
    } else if path.starts_with('/') {
        "/"
    } else {
        ""
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/').filter(|it| !matches!(*it, "" | ".")) {
        if part != ".." {
            parts.push(part);
        } else if parts.last().is_some_and(|it| !it.ends_with(':')) {
            parts.pop();
        }
    }
    let end = if parts.len() == 1 && parts[0].ends_with(':') { "/" } else { "" };
    format!("{start}{}{end}", parts.join("/"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_link_leads_into_the_folder_or_out_of_it() {
        let home = Path::new("C:\\Users\\user");
        let of = |path| placed("C:\\code\\app", Some(home), path);
        for (path, there) in [
            ("src/a.rs", "src/a.rs"),
            ("./src/../b.rs", "b.rs"),
            ("c:/Code/app\\src/a.rs", "src/a.rs"),
            ("/c/code/app/a.rs", "a.rs"),
            ("C:\\code\\app", ""),
            ("../b.md", "C:/code/b.md"),
            ("src/../../b.md", "C:/code/b.md"),
            ("C:/code/app/../b.md", "C:/code/b.md"),
            ("C:/code/apps/b.md", "C:/code/apps/b.md"),
            ("/C:/Users/me/b.md", "C:/Users/me/b.md"),
            ("~/Downloads/b.md", "C:/Users/user/Downloads/b.md"),
            ("C:/../../b.md", "C:/b.md"),
            ("\\\\box\\share\\b.md", "//box/share/b.md"),
        ] {
            assert_eq!(of(path), there, "{path}");
        }
        let of = |path| placed("/srv/app", None, path);
        for (path, there) in [
            ("/srv/app/a.rs", "a.rs"),
            ("/srv/App/a.rs", "/srv/App/a.rs"),
            ("../b.md", "/srv/b.md"),
            ("a\\b.md", "a\\b.md"),
            ("/c/b.md", "/c/b.md"),
            ("~/b.md", "~/b.md"),
        ] {
            assert_eq!(of(path), there, "{path}");
        }
    }

    #[test]
    fn a_link_to_the_folder_leads_into_it() {
        let around = tempfile::tempdir().unwrap();
        let (real, link) = (around.path().join("real"), around.path().join("link"));
        fs::create_dir(&real).unwrap();
        fs::write(real.join("a.md"), "").unwrap();
        fs::write(around.path().join("b.md"), "").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, &link).unwrap();
        #[cfg(windows)]
        {
            let mut make = std::process::Command::new("cmd");
            let made = make.args(["/c", "mklink", "/J"]).args([&link, &real]).output();
            assert!(made.unwrap().status.success());
        }
        let of = |root: &Path, path: &Path| led_in(&root.to_string_lossy(), &path.to_string_lossy());
        assert_eq!(of(&real, &link.join("a.md")).as_deref(), Some("a.md"));
        assert_eq!(of(&link, &real.join("a.md")).as_deref(), Some("a.md"));
        assert_eq!(of(&real, &around.path().join("b.md")), None);
        assert_eq!(of(&real, &real.join("gone.md")), None);
    }

    #[test]
    fn a_file_is_read_as_far_as_it_can_be_shown() {
        let folder = tempfile::tempdir().unwrap();
        let of = |name: &str| read(&folder.path().join(name).to_string_lossy().replace('\\', "/"));
        fs::write(folder.path().join("a.md"), "# A\n").unwrap();
        fs::write(folder.path().join("b.bin"), [0, 1]).unwrap();
        fs::write(folder.path().join("c.log"), vec![b'a'; LARGEST as usize + 1]).unwrap();
        fs::write(folder.path().join("d.log"), vec![b'a'; LARGEST as usize]).unwrap();
        assert!(matches!(of("a.md"), Ok(Content::Text { text, .. }) if text == "# A\n"));
        assert!(matches!(of("b.bin"), Ok(Content::Binary { bytes: 2, .. })));
        assert!(matches!(of("c.log"), Ok(Content::Large { bytes, .. }) if bytes == LARGEST + 1));
        assert!(matches!(of("d.log"), Ok(Content::Text { .. })));
        let why = |name: &str| of(name).unwrap_err().reason;
        assert_eq!((why(""), why("gone.md")), (Some(Reason::IsFolder), Some(Reason::NoFile)));
        assert_eq!(why("a.md/x"), Some(Reason::NoFile));
        // Nothing is asked of another computer.
        for path in ["//box.invalid/share/a.md", "\\\\.\\pipe\\a.b"] {
            assert_eq!(read(path).unwrap_err().reason, Some(Reason::OutsideProject), "{path}");
            assert!(!is_there(path));
        }
    }
}
