//! The text of Office files. No agent reads these by itself, so a message names a file with their text beside them.

mod archive;
mod markup;
mod rich;
mod sheets;

use std::collections::HashMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crucible_proto::Attachment;
use sha2::{Digest, Sha256};

use archive::Archive;
use markup::{Part, parts};

/// Larger ones are only named.
const LARGEST: u64 = 16 * 1024 * 1024;
/// So much of a text is kept, in bytes.
const LONGEST: usize = 1_000_000;

/// Writes the texts of those among `files` that are documents into `folder`, unless they are there. What cannot be read
/// is left out: the message still names the file itself.
pub fn prepare(folder: &Path, files: &[Attachment]) {
    for file in files.iter().filter(|it| !it.image) {
        let path = Path::new(&file.path);
        let Some(beside) = beside(folder, path).filter(|it| !it.exists()) else { continue };
        let Some(text) = text(path) else { continue };
        let written = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&beside, text));
        if let Err(error) = written {
            log::warn!("the text of a document could not be kept: {error}");
        }
    }
}

/// What a message says of the texts that are there. Empty if there are none.
pub fn told(folder: &Path, files: &[Attachment]) -> String {
    let mut said = String::new();
    for file in files.iter().filter(|it| !it.image) {
        if let Some(text) = beside(folder, Path::new(&file.path)).filter(|it| it.exists()) {
            let _ = write!(said, "\nThe text of {} is in {}", file.path, text.display());
        }
    }
    said
}

/// Where the text of a document belongs. Another one if the file changes.
fn beside(folder: &Path, path: &Path) -> Option<PathBuf> {
    kind(path)?;
    let about = std::fs::metadata(path).ok().filter(|it| it.is_file() && it.len() <= LARGEST)?;
    let changed = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    let of = format!("{}\n{}\n{changed}", path.display(), about.len());
    let hash: String = Sha256::digest(of).iter().take(12).map(|it| format!("{it:02x}")).collect();
    Some(folder.join(format!("text-{hash}.txt")))
}

type Reads = fn(Vec<u8>) -> Option<String>;

fn kind(path: &Path) -> Option<Reads> {
    let reads: Reads = match path.extension()?.to_str()?.to_lowercase().as_str() {
        "docx" => |it| words(&Archive::open(it)?),
        "xlsx" => |it| sheets::excel(&Archive::open(it)?),
        "pptx" => |it| slides(&Archive::open(it)?),
        "odt" | "odp" | "ods" => |it| sheets::open(&Archive::open(it)?),
        "epub" => |it| book(&Archive::open(it)?),
        "rtf" => |it| rich::text(&it),
        _ => return None,
    };
    Some(reads)
}

fn text(path: &Path) -> Option<String> {
    let mut text = kind(path)?(std::fs::read(path).ok()?)?;
    if text.len() > LONGEST {
        text.truncate(text.floor_char_boundary(LONGEST));
        text.push_str("\n…");
    }
    let text = tidy(&text);
    (!text.is_empty()).then_some(text)
}

/// Without spaces at the ends of lines and more than one empty line in a row.
fn tidy(text: &str) -> String {
    let mut tidy = String::with_capacity(text.len());
    for line in text.lines().map(str::trim_end) {
        if !line.is_empty() || !(tidy.is_empty() || tidy.ends_with("\n\n")) {
            tidy.push_str(line);
            tidy.push('\n');
        }
    }
    tidy.truncate(tidy.trim_end().len());
    tidy
}

/// The text of a part of a Word file or a slide, which name what they consist of alike.
fn paragraphs(xml: &str) -> String {
    let mut text = String::new();
    // How deep it is in what is not shown, in the words themselves, and in cells of tables.
    let (mut hidden, mut words, mut cells) = (0_u32, 0_u32, 0_u32);
    for part in parts(xml) {
        match part {
            Part::Open(tag) => match tag.name {
                // What was moved away, and what older programs show instead of the same thing before it.
                // Nor the places a paragraph sets for its tabs.
                "moveFrom" | "Fallback" | "tabs" => hidden += 1,
                "t" => words += 1,
                "tc" => cells += 1,
                "tab" if hidden == 0 && words == 0 => text.push('\t'),
                "br" | "cr" if hidden == 0 => text.push('\n'),
                _ => {}
            },
            Part::Close(name) => match name {
                "moveFrom" | "Fallback" | "tabs" => hidden = hidden.saturating_sub(1),
                "t" => words = words.saturating_sub(1),
                "p" if hidden == 0 => text.push(if cells > 0 { ' ' } else { '\n' }),
                "tc" => {
                    cells = cells.saturating_sub(1);
                    text.push('\t');
                }
                "tr" => text.push('\n'),
                _ => {}
            },
            Part::Text(said) if hidden == 0 && words > 0 => text.push_str(&said),
            Part::Text(_) => {}
        }
    }
    text
}

fn words(file: &Archive) -> Option<String> {
    let mut text = paragraphs(&file.read("word/document.xml")?);
    for more in ["word/footnotes.xml", "word/endnotes.xml", "word/comments.xml"] {
        let more = file.read(more).map(|it| paragraphs(&it)).unwrap_or_default();
        if !more.trim().is_empty() {
            let _ = write!(text, "\n\n{more}");
        }
    }
    Some(text)
}

fn slides(file: &Archive) -> Option<String> {
    let links = links(file, "ppt/", "presentation.xml");
    let order = file.read("ppt/presentation.xml")?;
    let slides = parts(&order).filter_map(|it| match it {
        // It has a number of its own beside the one that leads to the slide.
        Part::Open(tag) if tag.name == "sldId" => tag.prefixed("id"),
        _ => None,
    });
    let mut text = String::new();
    for (at, id) in slides.enumerate() {
        let Some(path) = links.get(&id) else { continue };
        let slide = file.read(path).map(|it| paragraphs(&it)).unwrap_or_default();
        let _ = write!(text, "# Slide {}\n\n{slide}\n", at + 1);
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let notes = self::links(file, &format!("{folder}/"), name);
        let notes = notes.values().find(|it| it.contains("notesSlide")).and_then(|it| file.read(it));
        if let Some(notes) = notes.map(|it| paragraphs(&it)).filter(|it| !it.trim().is_empty()) {
            let _ = write!(text, "Notes:\n{notes}\n");
        }
    }
    Some(text)
}

/// Where the ids in a part of an Office file lead to.
fn links(file: &Archive, folder: &str, name: &str) -> HashMap<String, String> {
    let list = file.read(&format!("{folder}_rels/{name}.rels")).unwrap_or_default();
    let links = parts(&list).filter_map(|it| match it {
        Part::Open(tag) if tag.name == "Relationship" => {
            Some((tag.get("Id")?, resolved(folder, &tag.get("Target")?)))
        }
        _ => None,
    });
    links.collect()
}

/// A path inside an archive, seen from a folder in it.
fn resolved(folder: &str, path: &str) -> String {
    let whole = if path.starts_with('/') { path.to_owned() } else { format!("{folder}{path}") };
    let mut names: Vec<&str> = Vec::new();
    for name in whole.split('/') {
        match name {
            "" | "." => {}
            ".." => drop(names.pop()),
            name => names.push(name),
        }
    }
    names.join("/")
}

fn book(file: &Archive) -> Option<String> {
    let container = file.read("META-INF/container.xml")?;
    let list = parts(&container).find_map(|it| match it {
        Part::Open(tag) if tag.name == "rootfile" => tag.get("full-path"),
        _ => None,
    })?;
    let folder = list.rsplit_once('/').map_or(String::new(), |it| format!("{}/", it.0));
    let (mut pages, mut text) = (HashMap::new(), String::new());
    let list = file.read(&list)?;
    for part in parts(&list) {
        let Part::Open(tag) = part else { continue };
        if tag.name == "item"
            && let Some((id, path)) = tag.get("id").zip(tag.get("href"))
        {
            pages.insert(id, resolved(&folder, &unescaped(&path)));
        } else if tag.name == "itemref"
            && let Some(page) = tag.get("idref").and_then(|it| file.read(pages.get(&it)?))
        {
            text.push_str(&page_of_web(&page));
            text.push_str("\n\n");
        }
    }
    Some(text)
}

/// `%20` is a space there.
fn unescaped(path: &str) -> String {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let [first, more @ ..] = rest {
        let hex = more.get(..2).filter(|_| *first == b'%').and_then(|it| str::from_utf8(it).ok());
        match hex.and_then(|it| u8::from_str_radix(it, 16).ok()) {
            Some(byte) => {
                bytes.push(byte);
                rest = &more[2..];
            }
            None => {
                bytes.push(*first);
                rest = more;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn page_of_web(page: &str) -> String {
    let (mut text, mut hidden) = (String::new(), 0_u32);
    for part in parts(page) {
        match part {
            Part::Open(tag) if matches!(tag.name, "head" | "script" | "style") => hidden += 1,
            Part::Close("head" | "script" | "style") => hidden = hidden.saturating_sub(1),
            Part::Close("p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "pre") => {
                text.push_str("\n\n");
            }
            Part::Close("li" | "tr" | "br") => text.push('\n'),
            Part::Close("td" | "th") => text.push('\t'),
            Part::Text(said) if hidden == 0 => {
                // Where its lines are broken says nothing.
                if said.starts_with(char::is_whitespace) && !text.ends_with(char::is_whitespace) {
                    text.push(' ');
                }
                text.push_str(&said.split_whitespace().collect::<Vec<_>>().join(" "));
                if said.ends_with(char::is_whitespace) && !text.ends_with(char::is_whitespace) {
                    text.push(' ');
                }
            }
            _ => {}
        }
    }
    text
}

#[cfg(test)]
mod tests;
