//! Reads a theme of VS Code, whose files may hold comments and need not say what they are. What is looked for in them
//! is as in DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_theme::{Both, Colors, Tone, vscode_tone};
use serde_json::{Map, Value};

use super::file::{Fault, Theme, is_taken, key, label};
use super::names;

/// A file of Crucible or of VS Code. `unnamed` is what a theme without a name is called.
pub fn read(content: &str, unnamed: &str) -> Result<Theme, Fault> {
    match value(content).ok_or(Fault::NotJson)? {
        Value::Object(file) if is_ours(&file) => theme(&file, unnamed),
        // A file of Crucible is plain JSON.
        _ => Theme::read(content.trim_start_matches('\u{feff}')),
    }
}

/// JSON as VS Code allows it.
fn value(content: &str) -> Option<Value> {
    serde_json::from_str(&plain(content.trim_start_matches('\u{feff}'))?).ok()
}

pub fn object(content: &str) -> Option<Map<String, Value>> {
    match value(content)? {
        Value::Object(it) => Some(it),
        _ => None,
    }
}

/// Whether VS Code would take the file for a theme.
fn is_ours(file: &Map<String, Value>) -> bool {
    let colors = file.get("colors").and_then(Value::as_object);
    file.get("version").and_then(Value::as_u64) != Some(super::file::VERSION)
        && (colors.is_some_and(|it| it.keys().any(|it| it.contains('.')))
            || file.get("tokenColors").is_some_and(Value::is_array))
}

/// What a file says that is for VS Code.
pub fn theme(file: &Map<String, Value>, unnamed: &str) -> Result<Theme, Fault> {
    let colors = file.get("colors").and_then(Value::as_object);
    let named = |name: &str| -> Option<Tone> { vscode_tone(colors?.get(name)?.as_str()?) };
    let dark = match file.get("type").and_then(Value::as_str).map(str::to_lowercase).as_deref() {
        Some("light" | "hc-light") => Some(false),
        Some("dark" | "hc-black") => Some(true),
        _ => None,
    };
    let (dark, colors) = Colors::of_vscode(dark, named).ok_or(Fault::NoGround)?;
    let said = |name: &str| label(&names::cut(&names::readable(file.get(name)?.as_str()?)));
    let name = said("displayName").or_else(|| said("name")).unwrap_or_else(|| unnamed.to_owned());
    let key = match key(&name) {
        it if is_taken(&it) => format!("{it}-vscode"),
        it => it,
    };
    let mut halves = Both { dark: None, light: None };
    *halves.of_mut(dark) = Some(colors);
    Ok(Theme { key, name, dark, halves, collection: None, managed: false })
}

/// JSON without the comments and the commas before a closing bracket that VS Code allows. `None` if a comment has no
/// end.
fn plain(content: &str) -> Option<String> {
    let mut made = String::with_capacity(content.len());
    // Where the last comma is, as long as only space followed it, and whether something was before it.
    let (mut comma, mut last) = (None, None);
    let mut rest = content;
    while let Some(letter) = rest.chars().next() {
        let taken = match letter {
            '"' => string(rest).unwrap_or(rest.len()),
            '/' if rest.starts_with("//") => {
                rest = &rest[rest.find(['\n', '\r']).unwrap_or(rest.len())..];
                continue;
            }
            '/' if rest.starts_with("/*") => {
                rest = &rest[2 + rest[2..].find("*/")? + 2..];
                // Two words do not become one.
                made.push(' ');
                continue;
            }
            _ => letter.len_utf8(),
        };
        if !letter.is_whitespace() {
            match (letter, comma) {
                (']' | '}', Some(at)) => made.replace_range(at..=at, " "),
                (',', _) if !matches!(last, None | Some('[' | '{' | ',' | ':')) => {
                    comma = Some(made.len());
                    last = Some(letter);
                    made.push(letter);
                    rest = &rest[taken..];
                    continue;
                }
                _ => {}
            }
            (comma, last) = (None, Some(letter));
        }
        made.push_str(&rest[..taken]);
        rest = &rest[taken..];
    }
    Some(made)
}

/// How long the string at the start is, with its quotes. `None` if it has no end.
pub fn string(rest: &str) -> Option<usize> {
    let mut escaped = false;
    for (at, letter) in rest.char_indices().skip(1) {
        match letter {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(at + 1),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use crucible_theme::Role;

    use super::*;

    fn ground(theme: &Theme) -> String {
        theme.half(theme.dark).expect("this version").get(Role::Canvas).to_string()
    }

    #[test]
    fn comments_and_commas_too_many_are_left_out() {
        for (from, want) in [
            ("{ // a\n \"a\": 1 }", "{ \n \"a\": 1 }"),
            ("[1/**/,2/* , */]", "[1 ,2 ]"),
            ("[1, 2, // b\n]", "[1, 2  \n]"),
            ("{\"a\": \"// \\\" , }\",}", "{\"a\": \"// \\\" , }\" }"),
            ("[,]", "[,]"),
            ("[1,,]", "[1,,]"),
            ("{\"a\":,}", "{\"a\":,}"),
        ] {
            assert_eq!(plain(from).as_deref(), Some(want));
        }
        assert_eq!(plain("{} /* no end"), None);
    }

    #[test]
    fn a_theme_of_vscode_is_told_from_one_of_ours() {
        let theirs = r##"{ /* a */ "name": "quiet-dark_soft", "colors": {"editor.background": "#101418",},
            "tokenColors": [{"scope": ["comment",]},], }"##;
        let theme = read(theirs, "?").expect("a theme");
        assert_eq!((theme.name.as_str(), theme.key.as_str()), ("Quiet Dark Soft", "quiet-dark-soft"));
        assert_eq!((theme.dark, ground(&theme).as_str(), theme.half(false)), (true, "#101418", None));

        let ours = r##"{"version": 1, "name": "A", "appearance": "dark", "colors": {"canvas": "#101418"}}"##;
        assert_eq!(read(&format!("\u{feff}{ours}"), "?"), Theme::read(ours));
        assert_eq!(read(&ours.replacen('{', "{ /* ours */", 1), "?"), Err(Fault::NotJson));
    }

    #[test]
    fn a_file_that_says_little_is_still_a_theme() {
        let file = |more: &str| format!("{{{more} \"colors\": {{\"editor.background\": \"#fafafa\"}}}}");
        let theme = |more: &str| read(&file(more), "Theirs").expect("a theme");
        assert_eq!((theme("").name.as_str(), theme("").dark), ("Theirs", false));
        assert!(theme("\"type\": \"hc-black\",").dark);
        let long = theme(&format!("\"name\": \"{}\",", "a".repeat(60)));
        assert_eq!(long.name.len(), super::super::file::NAME);
        // Names that mean one of our own themes elsewhere.
        let plus = theme("\"name\": \"Dark+\",");
        assert_eq!((plus.name.as_str(), plus.key.as_str()), ("Dark+", "dark-vscode"));
        assert_eq!(read("{\"tokenColors\": []}", "?"), Err(Fault::NoGround));
        assert_eq!(read("", "?"), Err(Fault::NotJson));
    }
}
