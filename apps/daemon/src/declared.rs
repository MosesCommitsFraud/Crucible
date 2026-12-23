//! The actions that a project offers in [`FILE`], for everyone who works on it. Reading them runs nothing: they do
//! nothing before the user has taken one over, and from then on it is the user's own copy.

use std::io::{ErrorKind, Read as _};
use std::path::Path;

use crucible_proto::ProjectAction;
use serde::Deserialize;

/// Within the project.
const FILE: &str = ".crucible/actions.json";
const LONGEST_FILE: u64 = 64 * 1024;
const MOST: usize = 50;

#[derive(Deserialize)]
struct Declared {
    actions: Vec<ProjectAction>,
}

/// None without the file. `Err` if it is there but says nothing that can be used.
pub fn read(project: &Path) -> Result<Vec<ProjectAction>, ()> {
    let path = project.join(FILE);
    match path.symlink_metadata() {
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(Vec::new());
        }
        _ => {}
    }
    // A link could show what is in a file somewhere else.
    let inside = || Some(path.canonicalize().ok()?.starts_with(project.canonicalize().ok()?));
    if inside() != Some(true) || !path.is_file() {
        return Err(());
    }
    let mut content = String::new();
    let file = std::fs::File::open(&path).map_err(drop)?;
    file.take(LONGEST_FILE + 1).read_to_string(&mut content).map_err(drop)?;
    if content.len() as u64 > LONGEST_FILE {
        return Err(());
    }
    let read: Declared = serde_json::from_str(content.trim_start_matches('\u{feff}')).map_err(drop)?;
    let fits = read.actions.len() <= MOST
        && ProjectAction::are_usable(&read.actions)
        && read.actions.iter().all(|it| is_plain(&it.name) && is_plain(&it.page) && is_said(&it.command));
    // Which keys start something is up to the user.
    let own = |it: ProjectAction| ProjectAction { keys: String::new(), ..it };
    if fits { Ok(read.actions.into_iter().map(own).collect()) } else { Err(()) }
}

/// Whether the user sees all of a command as it is: some signs hide others or turn their order around.
fn is_said(it: &str) -> bool {
    let hides = |it: char| {
        matches!(it, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
            || matches!(it, '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
    };
    it.chars().all(|it| !hides(it) && (!it.is_control() || matches!(it, '\n' | '\t')))
}

/// The same for what stands in one line.
fn is_plain(it: &str) -> bool {
    is_said(it) && !it.contains(['\n', '\t'])
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crucible_proto::ActionSign;

    use super::*;

    #[test]
    fn the_file_says_what_can_be_taken_over() {
        let folder = tempfile::tempdir().unwrap();
        let (project, file) = (folder.path(), folder.path().join(FILE));
        assert_eq!(read(project), Ok(Vec::new()));
        std::fs::create_dir(project.join(".crucible")).unwrap();
        assert_eq!(read(project), Ok(Vec::new()));
        let said = r#"{ "actions": [
            { "name": "Test", "command": "cargo test", "sign": "test", "keys": "mod+enter" },
            { "name": "Start", "command": "npm start\nsleep 1", "page": "localhost:5173", "on_worktree": true }
        ] }"#;
        std::fs::write(&file, said).unwrap();
        let found = read(project).unwrap();
        assert_eq!((found[0].sign, found[0].keys.as_str()), (ActionSign::Test, ""));
        assert!(found[1].on_worktree && found[1].page == "localhost:5173");

        let one = |name: &str, command: &str| serde_json::json!({ "name": name, "command": command });
        for wrong in [
            "{".to_owned(),
            "[]".to_owned(),
            serde_json::json!({ "actions": [one("a", "")] }).to_string(),
            serde_json::json!({ "actions": [one("a", "b"), one("a", "c")] }).to_string(),
            serde_json::json!({ "actions": [one("a", "echo \u{202e}b")] }).to_string(),
            serde_json::json!({ "actions": [one("a", "echo \u{e0041}")] }).to_string(),
            serde_json::json!({ "actions": [one("a\nb", "c")] }).to_string(),
            format!("{{ \"actions\": [] }}{}", " ".repeat(LONGEST_FILE as usize)),
        ] {
            std::fs::write(&file, &wrong).unwrap();
            assert_eq!(read(project), Err(()), "{}", &wrong[..wrong.len().min(80)]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_project_is_not_followed() {
        let (folder, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(other.path().join("a.json"), r#"{ "actions": [] }"#).unwrap();
        std::fs::create_dir(folder.path().join(".crucible")).unwrap();
        std::os::unix::fs::symlink(other.path().join("a.json"), folder.path().join(FILE)).unwrap();
        assert_eq!(read(folder.path()), Err(()));
    }
}
