//! How long Claude Code keeps the conversations of an account that the user added here.

use std::io::{ErrorKind, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};

const KEY: &str = "cleanupPeriodDays";
const DAYS: u32 = 365;

/// Claude Code deletes conversations after 30 days unless its settings say otherwise. An account that was added has
/// a folder of its own and does not read the user's usual settings, so it says so there. What the user has set in
/// it stays. As an argument of a session it would not count for the times its program is only asked something, and it
/// would come before what the user has set.
pub fn keep_long(folder: &Path) {
    if let Err(error) = write(folder) {
        log::warn!("conversations of an account may be deleted after 30 days: {error:#}");
    }
}

fn write(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let path = folder.join("settings.json");
    // One that leads elsewhere may be that of another account.
    if std::fs::symlink_metadata(&path).is_ok_and(|it| it.is_symlink()) {
        return Ok(());
    }
    let text = match std::fs::read(&path) {
        Ok(bytes) => String::from_utf8(bytes).context("settings.json is no text")?,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    let Some(text) = longer(&text)? else { return Ok(()) };
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(text.as_bytes())?;
    file.persist(&path)?;
    Ok(())
}

/// The settings with the time in them, or nothing if there is one. Everything else stays as it is written.
fn longer(text: &str) -> Result<Option<String>> {
    let written = text.trim_start_matches('\u{feff}').trim();
    if written.is_empty() {
        return Ok(Some(format!("{{\n  \"{KEY}\": {DAYS}\n}}\n")));
    }
    let known: serde_json::Value = serde_json::from_str(written).context("settings.json cannot be read")?;
    let Some(known) = known.as_object() else { bail!("settings.json holds no settings") };
    if known.contains_key(KEY) {
        return Ok(None);
    }
    let after = text.find('{').context("settings.json holds no settings")? + 1;
    let end = if known.is_empty() { "\n" } else { "," };
    let rest = if known.is_empty() { text[after..].trim_start() } else { &text[after..] };
    Ok(Some(format!("{}\n  \"{KEY}\": {DAYS}{end}{rest}", &text[..after])))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn only_a_time_that_is_missing_is_written() {
        let of = |text: &str| longer(text).unwrap();
        let alone = "{\n  \"cleanupPeriodDays\": 365\n}\n";
        assert_eq!(of("").as_deref(), Some(alone));
        assert_eq!(of("{}\n").as_deref(), Some(alone));
        assert_eq!(
            of("{\r\n  \"z\": 1,\r\n  \"a\": {\"cleanupPeriodDays\": 5}\r\n}").as_deref(),
            Some(
                "{\n  \"cleanupPeriodDays\": 365,\r\n  \"z\": 1,\r\n  \"a\": {\"cleanupPeriodDays\": 5}\r\n}"
            )
        );
        for theirs in
            ["{\"cleanupPeriodDays\": 7}", "{\"cleanupPeriodDays\": null}", "{\"cleanupPeriodDays\":9999}"]
        {
            assert_eq!(of(theirs), None, "{theirs}");
        }
        for broken in ["{", "[]", "{\"a\": 1,}", "// mine\n{}"] {
            assert!(longer(broken).is_err(), "{broken}");
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_stays_as_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        std::fs::write(&path, "{ \"model\": ").unwrap();
        keep_long(folder.path());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ \"model\": ");
        assert_eq!(folder.path().read_dir().unwrap().count(), 1);
        std::fs::write(&path, "{\"model\":\"opus\"}").unwrap();
        keep_long(folder.path());
        let once = std::fs::read_to_string(&path).unwrap();
        keep_long(folder.path());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), once);
        assert_eq!(once, "{\n  \"cleanupPeriodDays\": 365,\"model\":\"opus\"}");
    }
}
