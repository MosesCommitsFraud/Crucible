//! A file in Markdown as it reads. What it names is looked for from the folder it is in.

use std::collections::HashMap;

use crucible_kit::{Link, Look, Place, image_sources, is_web};
use rune::{Cursor, El, Image, PointerPress, ScrollSpec, Tx, col, row};

use crate::view::Access;
use crate::{Browser, Text};

/// Where a link in a file leads.
#[derive(Debug, PartialEq)]
enum Lead {
    Web(String),
    File(Place),
    Folder(String),
}

impl Browser {
    /// Nothing for a place in the same text, and for what only other programs understand.
    fn lead(&self, from: &str, url: &str) -> Option<Lead> {
        if is_web(url) {
            return Some(Lead::Web(url.to_owned()));
        }
        let (named, anchor) = url.split_once('#').unwrap_or((url, ""));
        let named = named.split('?').next().unwrap_or_default();
        // One letter is a drive of Windows and no scheme.
        let scheme = named.split_once(':').is_some_and(|it| it.0.len() > 1 && !it.0.contains('/'));
        if named.is_empty() || scheme || named.starts_with("//") {
            return None;
        }
        let path = self.found_from(from, named);
        let line = anchor.strip_prefix('L').and_then(|it| it.split('-').next()?.parse().ok());
        if path.is_empty() || named.ends_with('/') || self.is_folder(&path) {
            return Some(Lead::Folder(path));
        }
        Some(Lead::File(Place { path, line }))
    }

    /// The path of what a file names. Some mean the folder of the project instead of that of the file.
    fn found_from(&self, from: &str, named: &str) -> String {
        let named = unescaped(named).replace('\\', "/");
        let near = joined(from.rsplit_once('/').map_or("", |it| it.0), &named);
        let above = joined("", named.trim_start_matches('/'));
        let known = |path: &str| self.lists(path) || self.is_folder(path);
        if !known(&near) && known(&above) { above } else { near }
    }

    pub fn lists(&self, path: &str) -> bool {
        self.files.as_ref().is_some_and(|it| it.paths.iter().any(|it| it == path))
    }

    pub fn is_folder(&self, path: &str) -> bool {
        let within = |it: &String| it.strip_prefix(path).is_some_and(|it| it.starts_with('/'));
        self.files.as_ref().is_some_and(|it| it.paths.iter().any(within))
    }

    /// Checks a box of a list or clears it, in the text and so in the file. `at` is where its bracket opens.
    fn tick(&mut self, at: usize, checked: bool, tx: &mut Tx) {
        let Some(page) = self.page_mut() else { return };
        let boxed =
            page.edit.text.as_bytes().get(at..at + 3).is_some_and(|it| it[0] == b'[' && it[2] == b']');
        if !boxed {
            return;
        }
        let (anchor, focus) = (page.edit.anchor, page.edit.focus);
        page.edit.set_selection(at + 1, at + 2);
        page.edit.insert(if checked { "x" } else { " " });
        page.edit.set_selection(anchor, focus);
        self.look();
        self.typed_now(tx);
    }
}

/// `named` as it is reached from `folder`, without the steps back.
fn joined(folder: &str, named: &str) -> String {
    let whole = named.starts_with('/') || named.as_bytes().get(1) == Some(&b':');
    let folder = if whole { "" } else { folder };
    let mut parts: Vec<&str> = Vec::new();
    for part in folder.split('/').chain(named.split('/')).filter(|it| !it.is_empty() && *it != ".") {
        match part {
            ".." if parts.last().is_some_and(|it| *it != "..") => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    let root = if folder.starts_with('/') || named.starts_with('/') { "/" } else { "" };
    format!("{root}{}", parts.join("/"))
}

/// Without the signs that addresses write as numbers, such as `%20`.
pub fn unescaped(named: &str) -> String {
    let bytes = named.as_bytes();
    let mut read = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let code = bytes.get(at + 1..at + 3).filter(|_| *byte == b'%');
        let code = code.and_then(|it| u8::from_str_radix(std::str::from_utf8(it).ok()?, 16).ok());
        read.push(code.unwrap_or(*byte));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(read).unwrap_or_else(|_| named.to_owned())
}

/// Where the text begins after what some programs write above it, between two lines of dashes.
fn after_front(text: &str) -> usize {
    let start = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let mut at = start;
    for (number, line) in text[start..].split_inclusive('\n').enumerate() {
        at += line.len();
        let sign = line.trim_end();
        match number {
            0 if sign != "---" => return 0,
            0 => {}
            _ if sign == "---" || sign == "..." => return at,
            _ => {}
        }
    }
    0
}

pub(crate) fn rendered<S: 'static>(state: &S, path: &str, page: &Text, look: &Look, access: Access<S>) -> El {
    let browser = (access.read)(state);
    let from = after_front(&page.edit.text);
    let written = &page.edit.text[from..];
    let pictures: HashMap<String, (String, Image)> = image_sources(written)
        // Outside of the project only what the user has asked for is read.
        .filter(|_| browser.may_write())
        .filter(|it| !is_web(it) && !it.starts_with("data:"))
        .filter_map(|source| {
            let path = browser.found_from(path, source.split(['?', '#']).next()?);
            let image = (access.pictured)(state, &path)?;
            Some((source.to_owned(), (path, image)))
        })
        .collect();
    let pictures = std::rc::Rc::new(pictures);
    let images = pictures.clone();
    let (edge, name) = (look.theme.t.border, look.texts.preview_named);
    let (origin, offered) = (path.to_owned(), path.to_owned());
    let said = look
        .markdown(written)
        .key("md-file")
        // Only the blocks and rows of tables in sight are laid out.
        .windowed(true)
        .images(move |source| images.get(source).map(|it| it.1.clone()))
        .image_frame(move |drawn, frame| {
            let Some((path, _)) = pictures.get(frame.src) else { return drawn };
            let said = if frame.alt.trim().is_empty() { path } else { frame.alt };
            let (path, offered) = (path.clone(), path.clone());
            let drawn = drawn
                .radius(8.0)
                .border(1.0, edge.alpha(edge.a * 0.4))
                .cursor(Cursor::ZoomIn)
                .role("button")
                .focusable(true)
                .label(name.replacen("{}", said, 1))
                .on_press(move |state: &mut S| (access.enlarge)(state, &path));
            match access.offer_picture {
                Some(offer) => {
                    drawn.on_secondary_press(move |state: &mut S, at: PointerPress, _: &mut Tx| {
                        offer(state, &offered, at);
                    })
                }
                None => drawn,
            }
        })
        .link_targets(|url| !url.starts_with('#') && (is_web(url) || !url.contains("://")))
        .on_link_key(0)
        .on_link_tx(move |state: &mut S, url, tx: &mut Tx| match (access.read)(state).lead(&origin, url) {
            Some(Lead::Web(address)) => (access.follow)(state, Link::Web(address), tx),
            Some(Lead::File(place)) => (access.open)(state, &place.path, place.line, tx),
            Some(Lead::Folder(path)) => (access.folder)(state, &path, tx),
            None => {}
        })
        .on_link_secondary_key(0)
        .on_link_secondary(move |state: &mut S, url, at, _| {
            let link = match (access.read)(state).lead(&offered, url) {
                Some(Lead::Web(address)) => Link::Web(address),
                Some(Lead::File(place)) => Link::File(place),
                _ => return,
            };
            (access.offer_link)(state, link, at);
        });
    let said = if access.writable && browser.may_write() {
        said.on_task_tx(move |state: &mut S, _, at, checked, tx: &mut Tx| {
            (access.write)(state).tick(from + at, checked, tx);
        })
    } else {
        said.tasks_read_only()
    };
    let said = said.build(&look.theme.kit);
    let said = col().key("said").w_full().max_w(look.chat).px(24.0).py(16.0).child(said);
    col()
        .key(format!("rendered-{path}"))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(row().key("middle").w_full().justify_center().child(said))
}

#[cfg(test)]
mod tests {
    use crucible_proto::{Content, Files};

    use super::*;

    #[test]
    fn a_link_leads_from_the_folder_of_its_file() {
        let paths = ["docs/build plan.md", "docs/img/a.png", "src/main.rs", "README.md"];
        let files = Files { paths: paths.map(str::to_owned).to_vec(), cut: false };
        let browser = Browser { files: Some(files), ..Browser::default() };
        let lead = |url: &str| browser.lead("docs/start.md", url);
        let file = |path: &str, line| Some(Lead::File(Place { path: path.into(), line }));
        assert_eq!(lead("build%20plan.md#next"), file("docs/build plan.md", None));
        assert_eq!(lead("../src/main.rs#L12-L20"), file("src/main.rs", Some(12)));
        assert_eq!(lead("./img/a.png?raw=true"), file("docs/img/a.png", None));
        // From the top of the project, as some write it.
        assert_eq!(lead("/README.md"), file("README.md", None));
        assert_eq!(lead("src/main.rs"), file("src/main.rs", None));
        assert_eq!(lead("gone.md"), file("docs/gone.md", None));
        assert_eq!(lead("img"), Some(Lead::Folder("docs/img".into())));
        assert_eq!(lead(".."), Some(Lead::Folder(String::new())));
        assert_eq!(lead("https://a.example/b"), Some(Lead::Web("https://a.example/b".into())));
        assert_eq!((lead("#next"), lead("mailto:a@b.example")), (None, None));
        assert_eq!(browser.found_from("C:/a/b.md", "../c.png"), "C:/c.png");
        assert_eq!(browser.found_from("/srv/a/b.md", "c.png"), "/srv/a/c.png");
    }

    #[test]
    fn what_stands_above_a_text_is_left_out() {
        for (text, rest) in [
            ("---\ntitle: A\n---\n# B", "# B"),
            ("\u{feff}---\n...\nB", "B"),
            ("---\nno end", "---\nno end"),
            ("# B\n---\n", "# B\n---\n"),
        ] {
            assert_eq!(&text[after_front(text)..], rest);
        }
    }

    #[test]
    fn a_box_is_checked_in_the_text() {
        let mut browser = Browser::default();
        browser.open("a.md", None, &mut Tx::default());
        let text = "- [ ] one\n- [x] two\n";
        browser.read("a.md", Ok(Content::Text { text: text.into(), version: "1".into() }));
        browser.tick(2, true, &mut Tx::default());
        browser.tick(12, false, &mut Tx::default());
        // Not a box any more.
        browser.tick(5, true, &mut Tx::default());
        assert_eq!(browser.opened_text(), Some("- [x] one\n- [ ] two\n"));
        assert_eq!(browser.save().len(), 1);
    }
}
