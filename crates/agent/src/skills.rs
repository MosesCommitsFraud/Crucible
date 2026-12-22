//! Reads which skills lie in a folder, for the time before an agent has said which ones it has.

use std::path::Path;

/// What a `SKILL.md` says about itself.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub folder: String,
    pub name: Option<String>,
    pub detail: String,
}

/// The skills in `folder`, each in a folder of its own, by name. Those that only the agent may use are left out.
pub fn read(folder: &Path) -> Vec<Found> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let found = entries.filter_map(|it| {
        let about = std::fs::read_to_string(it.path().join("SKILL.md")).ok()?;
        about_it(&it.file_name().to_string_lossy(), &about)
    });
    let mut found: Vec<Found> = found.collect();
    found.sort_by(|a, b| a.folder.cmp(&b.folder));
    found
}

fn about_it(folder: &str, about: &str) -> Option<Found> {
    let mut found = Found { folder: folder.to_owned(), ..Found::default() };
    let mut lines = about.lines().map(str::trim_end);
    if lines.next() != Some("---") {
        return Some(found);
    }
    let mut lines = lines.take_while(|it| *it != "---").peekable();
    while let Some(line) = lines.next() {
        let Some((key, value)) = line.split_once(':').filter(|_| !line.starts_with(char::is_whitespace))
        else {
            continue;
        };
        let mut value = value.trim().to_owned();
        // A longer text stands below, further in.
        if value.is_empty() || value.starts_with(['>', '|']) {
            value.clear();
        }
        while let Some(more) = lines.next_if(|it| it.starts_with(char::is_whitespace)) {
            value = format!("{value} {}", more.trim()).trim().to_owned();
        }
        let bare = ['"', '\''].into_iter().find_map(|it| value.strip_prefix(it)?.strip_suffix(it));
        let value = bare.unwrap_or(&value).to_owned();
        match key {
            "name" => found.name = Some(value).filter(|it| !it.is_empty()),
            "description" => found.detail = value,
            "user-invocable" if ["false", "no", "off"].contains(&value.as_str()) => return None,
            _ => {}
        }
    }
    Some(found)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_of_skills_is_read() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str, about: &str| {
            std::fs::create_dir(folder.path().join(name)).unwrap();
            std::fs::write(folder.path().join(name).join("SKILL.md"), about).unwrap();
        };
        write("notes", "---\nname: release-notes\ndescription: \"Writes: notes\"\n---\n# Notes\nname: no");
        write("folded", "---\r\ndescription: >-\r\n  One\r\n  two\r\nlicense: MIT\r\n---\r\n");
        write("bare", "# Bare");
        write("hidden", "---\nuser-invocable: false\n---\n");
        std::fs::create_dir(folder.path().join("empty")).unwrap();
        let found = |folder: &str, name: Option<&str>, detail: &str| Found {
            folder: folder.into(),
            name: name.map(str::to_owned),
            detail: detail.into(),
        };
        let expected = [
            found("bare", None, ""),
            found("folded", None, "One two"),
            found("notes", Some("release-notes"), "Writes: notes"),
        ];
        assert_eq!(read(folder.path()), expected);
        assert!(read(&folder.path().join("missing")).is_empty());
    }
}
