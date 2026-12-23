//! What commands in the background write to a file.

use std::fs::File;
use std::io::{Read, Result, Seek, SeekFrom};
use std::path::Path;

/// So much of the end is read. The window only shows a few lines of it.
const MOST: u64 = 16 * 1024;

/// The end of a file that is still being written, as a terminal would show it but without colours.
pub fn end(path: &Path) -> Result<String> {
    // Opening something else, such as a pipe, could wait forever.
    if !std::fs::metadata(path)?.is_file() {
        return Ok(String::new());
    }
    let mut file = File::open(path)?;
    let from = file.metadata()?.len().saturating_sub(MOST);
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.take(MOST).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    // The first line is cut off somewhere, unless there is no other.
    let text = if from > 0 { text.split_once('\n').map_or(&*text, |it| it.1) } else { &text };
    Ok(crucible_forge::log(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_end_of_much_is_read() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("b1.output");
        assert!(end(&path).is_err() && end(folder.path()).unwrap().is_empty());
        std::fs::write(&path, "\u{1b}[32mready\u{1b}[0m\r\n10%\r20%\n").unwrap();
        assert_eq!(end(&path).unwrap(), "ready\n20%");
        let many: Vec<String> = (0..9000).map(|it| format!("line {it}")).collect();
        std::fs::write(&path, many.join("\n")).unwrap();
        let read = end(&path).unwrap();
        assert!(read.starts_with("line ") && read.ends_with("line 8999") && read.len() < 16 * 1024);
    }
}
