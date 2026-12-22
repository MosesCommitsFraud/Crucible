//! The rich text of Jira, the Atlassian Document Format, as Markdown and back.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};
use serde_json::{Value, json};

use crate::read::{LONGEST, list};

/// A text as Markdown, with the names of what that cannot show.
pub fn read(document: &Value) -> String {
    let said = document.as_str().map_or_else(|| blocks(document, "\n\n"), str::to_owned);
    said.chars().take(LONGEST).collect()
}

fn attribute<'a>(node: &'a Value, name: &str) -> &'a str {
    node["attrs"][name].as_str().unwrap_or_default()
}

fn blocks(node: &Value, between: &str) -> String {
    let all = list(&node["content"]).iter().map(block).filter(|it| !it.is_empty());
    all.collect::<Vec<_>>().join(between)
}

fn block(node: &Value) -> String {
    match node["type"].as_str().unwrap_or_default() {
        "paragraph" => unmarked(&words(node)),
        "heading" => {
            let level = node["attrs"]["level"].as_u64().unwrap_or(1).clamp(1, 6) as usize;
            format!("{} {}", "#".repeat(level), words(node))
        }
        "bulletList" => items(node, |_| "- ".into()),
        "orderedList" => {
            let first = node["attrs"]["order"].as_u64().unwrap_or(1);
            items(node, |at| format!("{}. ", first + at as u64))
        }
        "taskList" => {
            let tasks = list(&node["content"]).iter().map(|it| match it["type"].as_str() {
                Some("taskItem") => {
                    let done = if attribute(it, "state") == "DONE" { "x" } else { " " };
                    format!("- [{done}] {}", words(it))
                }
                _ => behind(&block(it), "  ", "  "),
            });
            tasks.collect::<Vec<_>>().join("\n")
        }
        "codeBlock" => {
            let code: String = list(&node["content"]).iter().filter_map(|it| it["text"].as_str()).collect();
            let fence = fence(&code, 3);
            format!("{fence}{}\n{code}\n{fence}", attribute(node, "language"))
        }
        "blockquote" | "panel" => behind(&blocks(node, "\n\n"), "> ", "> "),
        "rule" => "---".into(),
        "expand" | "nestedExpand" => {
            let title = attribute(node, "title");
            let title = if title.is_empty() { String::new() } else { format!("**{}**\n\n", plain(title)) };
            title + &blocks(node, "\n\n")
        }
        "table" => table(node),
        _ if node["content"].is_array() => blocks(node, "\n\n"),
        _ => word(node),
    }
}

fn items(node: &Value, mark: impl Fn(usize) -> String) -> String {
    let item = |(at, item): (usize, &Value)| {
        let mut said = String::new();
        for part in list(&item["content"]) {
            if !said.is_empty() {
                // Only a list may follow without a gap. Other text would go on with the line before.
                let list = matches!(part["type"].as_str(), Some("bulletList" | "orderedList"));
                said.push_str(if list { "\n" } else { "\n\n" });
            }
            said.push_str(&block(part));
        }
        let mark = mark(at);
        behind(&said, &mark, &" ".repeat(mark.len()))
    };
    list(&node["content"]).iter().enumerate().map(item).collect::<Vec<_>>().join("\n")
}

/// Each line behind some signs, the first one behind others.
fn behind(said: &str, first: &str, others: &str) -> String {
    let lines = said.split('\n').enumerate().map(|(at, line)| {
        let signs = if at == 0 { first } else { others };
        format!("{signs}{line}").trim_end().to_owned()
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn table(node: &Value) -> String {
    let cell = |it: &Value| blocks(it, " ").replace("\\\n", " ").replace('\n', " ").replace('|', "\\|");
    let rows: Vec<Vec<String>> =
        list(&node["content"]).iter().map(|row| list(&row["content"]).iter().map(cell).collect()).collect();
    // Cells may be merged, so rows differ in length.
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
    if wide == 0 {
        return String::new();
    }
    let line = |cells: &[String]| {
        let cells = (0..wide).map(|at| cells.get(at).map_or("", String::as_str));
        format!("| {} |", cells.collect::<Vec<_>>().join(" | "))
    };
    let mut lines: Vec<String> = rows.iter().map(|it| line(it)).collect();
    lines.insert(1, line(&vec!["---".to_owned(); wide]));
    lines.join("\n")
}

fn words(node: &Value) -> String {
    list(&node["content"]).iter().map(word).collect()
}

fn word(node: &Value) -> String {
    match node["type"].as_str().unwrap_or_default() {
        "text" => marked(node),
        "hardBreak" => "\\\n".into(),
        "mention" | "status" => plain(attribute(node, "text")),
        "emoji" => {
            let sign = attribute(node, "text");
            if sign.is_empty() { attribute(node, "shortName").into() } else { sign.into() }
        }
        "inlineCard" | "blockCard" | "embedCard" => attribute(node, "url").into(),
        "date" => {
            node["attrs"]["timestamp"].as_str().and_then(|it| it.parse().ok()).map_or_else(String::new, day)
        }
        // Jira gives the file itself only to those who are signed in.
        "media" | "mediaInline" => {
            let name = attribute(node, "alt");
            format!("*{}*", if name.is_empty() { "…".into() } else { plain(name) })
        }
        _ => words(node),
    }
}

fn marked(node: &Value) -> String {
    let said = node["text"].as_str().unwrap_or_default();
    let marks = list(&node["marks"]);
    let has = |name: &str| marks.iter().any(|it| it["type"] == name);
    // Signs only count next to a word, so the spaces around it stay outside.
    let core = said.trim();
    if core.is_empty() {
        return said.into();
    }
    let mut text = if has("code") { code(core) } else { plain(core) };
    if !has("code") {
        for (name, sign) in [("em", "*"), ("strong", "**"), ("strike", "~~")] {
            if has(name) {
                text = format!("{sign}{text}{sign}");
            }
        }
    }
    if let Some(to) = marks.iter().find(|it| it["type"] == "link").map(|it| attribute(it, "href")) {
        text = format!("[{text}](<{}>)", to.replace(['<', '>', '\n'], ""));
    }
    let start = said.len() - said.trim_start().len();
    format!("{}{text}{}", &said[..start], &said[start + core.len()..])
}

/// The text with a sign before all that Markdown would take for one of its own.
fn plain(said: &str) -> String {
    let mut text = String::with_capacity(said.len());
    let mut before = None;
    let mut rest = said.chars().peekable();
    while let Some(it) = rest.next() {
        let of_word = |it: Option<char>| it.is_some_and(char::is_alphanumeric);
        let counts = match it {
            '\\' | '`' | '*' | '~' | '[' | ']' | '<' | '&' => true,
            '_' => !(of_word(before) && of_word(rest.peek().copied())),
            _ => false,
        };
        if counts {
            text.push('\\');
        }
        text.push(it);
        before = Some(it);
    }
    text
}

/// A paragraph in which no line starts like a heading, a quote or a list.
fn unmarked(said: &str) -> String {
    let line = |line: &str| {
        let start = line.trim_start();
        let digits = start.len() - start.trim_start_matches(|it: char| it.is_ascii_digit()).len();
        let at = if start.starts_with(['#', '>', '+', '-', '=']) {
            0
        } else if digits > 0 && start[digits..].starts_with(['.', ')']) {
            digits
        } else {
            return line.to_owned();
        };
        let at = line.len() - start.len() + at;
        format!("{}\\{}", &line[..at], &line[at..])
    };
    said.split('\n').map(line).collect::<Vec<_>>().join("\n")
}

/// More of these signs in a row than the code has, so that it cannot end itself.
fn fence(code: &str, least: usize) -> String {
    let longest = code.split(|it| it != '`').map(str::len).max().unwrap_or(0);
    "`".repeat(least.max(longest + 1))
}

fn code(said: &str) -> String {
    let fence = if said.contains('`') { fence(said, 1) } else { "`".into() };
    let gap = if said.starts_with('`') || said.ends_with('`') { " " } else { "" };
    format!("{fence}{gap}{said}{gap}{fence}")
}

/// A day such as `2026-12-20` of a moment in milliseconds since 1970, after Howard Hinnant's `civil_from_days`.
fn day(at: i64) -> String {
    let days = at.div_euclid(86_400_000) + 719_468;
    let (era, of_era) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let date = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    format!("{:04}-{month:02}-{date:02}", year + era * 400 + i64::from(month <= 2))
}

/// Markdown as a document. Jira refuses a whole one over a single part that is where it must not be, so in lists and
/// quotes there is only text, more lists and code.
pub fn write(markdown: &str) -> Value {
    let mut writer = Writer { open: vec![Open::new("doc", Value::Null)], ..Writer::default() };
    let with = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    for event in Parser::new_ext(markdown, with) {
        writer.take(event);
    }
    writer.end_loose();
    let content = writer.open.pop().map(|it| it.content).unwrap_or_default();
    json!({ "version": 1, "type": "doc", "content": content })
}

#[derive(Default)]
struct Open {
    kind: &'static str,
    attributes: Value,
    content: Vec<Value>,
    /// A paragraph that nothing in the Markdown began, for text that stands in an item or a cell by itself.
    loose: bool,
}

impl Open {
    fn new(kind: &'static str, attributes: Value) -> Self {
        Self { kind, attributes, ..Self::default() }
    }

    fn done(self) -> Value {
        let mut node = json!({ "type": self.kind });
        if !self.attributes.is_null() {
            node["attrs"] = self.attributes;
        }
        if !self.content.is_empty() {
            node["content"] = self.content.into();
        }
        node
    }
}

/// What the end of something in the Markdown ends here.
enum Ends {
    Node,
    Mark,
    /// The address, for one without a text, and how much was said before it.
    Image(String, usize),
    Nothing,
}

#[derive(Default)]
struct Writer {
    open: Vec<Open>,
    marks: Vec<Value>,
    ends: Vec<Ends>,
    /// Counts the texts.
    said: usize,
}

impl Writer {
    fn take(&mut self, event: Event) {
        match event {
            Event::Start(tag) => {
                let ends = self.start(tag);
                self.ends.push(ends);
            }
            Event::End(_) => match self.ends.pop() {
                Some(Ends::Node) => {
                    self.end_loose();
                    self.end();
                }
                Some(Ends::Mark) => drop(self.marks.pop()),
                Some(Ends::Image(address, before)) => {
                    if self.said == before {
                        self.text(&address);
                    }
                    self.marks.pop();
                }
                Some(Ends::Nothing) => self.end_loose(),
                None => {}
            },
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => self.text(&text),
            Event::Code(code) => {
                self.marks.push(json!({ "type": "code" }));
                self.text(&code);
                self.marks.pop();
            }
            Event::SoftBreak => self.text(" "),
            Event::HardBreak => self.word(json!({ "type": "hardBreak" })),
            Event::Rule => {
                self.end_loose();
                if !self.within() {
                    self.add(json!({ "type": "rule" }));
                }
            }
            Event::TaskListMarker(done) => self.text(if done { "[x] " } else { "[ ] " }),
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag) -> Ends {
        let mark = match &tag {
            Tag::Emphasis => json!({ "type": "em" }),
            Tag::Strong => json!({ "type": "strong" }),
            Tag::Strikethrough => json!({ "type": "strike" }),
            Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                json!({ "type": "link", "attrs": { "href": &**dest_url } })
            }
            _ => Value::Null,
        };
        if !mark.is_null() {
            self.marks.push(mark);
            return match tag {
                Tag::Image { dest_url, .. } => Ends::Image(dest_url.into_string(), self.said),
                _ => Ends::Mark,
            };
        }
        self.end_loose();
        let (within, none) = (self.within(), Value::Null);
        let (kind, attributes) = match tag {
            Tag::Paragraph => ("paragraph", none),
            Tag::Heading { .. } if within => ("paragraph", none),
            Tag::Heading { level, .. } => ("heading", json!({ "level": level as u8 })),
            Tag::CodeBlock(CodeBlockKind::Fenced(language)) if !language.is_empty() => {
                ("codeBlock", json!({ "language": &*language }))
            }
            Tag::CodeBlock(_) => ("codeBlock", none),
            Tag::BlockQuote(_) if !within => ("blockquote", none),
            Tag::List(Some(first)) if first != 1 => ("orderedList", json!({ "order": first })),
            Tag::List(Some(_)) => ("orderedList", none),
            Tag::List(None) => ("bulletList", none),
            Tag::Item => ("listItem", none),
            Tag::Table(_) if !within => ("table", none),
            Tag::TableHead | Tag::TableRow if self.is("table") => ("tableRow", none),
            Tag::TableCell if self.is("tableRow") => {
                let first = self.open[self.open.len() - 2].content.is_empty();
                (if first { "tableHeader" } else { "tableCell" }, none)
            }
            _ => return Ends::Nothing,
        };
        self.open.push(Open::new(kind, attributes));
        Ends::Node
    }

    fn is(&self, kind: &str) -> bool {
        self.open.last().is_some_and(|it| it.kind == kind)
    }

    /// Whether this is in a list or a quote.
    fn within(&self) -> bool {
        self.open.iter().any(|it| matches!(it.kind, "listItem" | "blockquote"))
    }

    fn add(&mut self, node: Value) {
        if let Some(open) = self.open.last_mut() {
            open.content.push(node);
        }
    }

    fn end(&mut self) {
        let Some(mut open) = self.open.pop() else { return };
        let starts = open.content.first().map(|it| it["type"].clone());
        let needs = match open.kind {
            "listItem" => starts.is_none_or(|it| it != "paragraph" && it != "codeBlock"),
            "tableHeader" | "tableCell" | "blockquote" => starts.is_none(),
            _ => false,
        };
        if needs {
            open.content.insert(0, json!({ "type": "paragraph" }));
        }
        if open.kind == "codeBlock"
            && let Some(Value::String(code)) = open.content.last_mut().map(|it| &mut it["text"])
        {
            code.truncate(code.trim_end_matches('\n').len());
            if code.is_empty() {
                open.content.pop();
            }
        }
        self.add(open.done());
    }

    fn end_loose(&mut self) {
        if self.open.last().is_some_and(|it| it.loose) {
            self.end();
        }
    }

    fn word(&mut self, node: Value) {
        if !["paragraph", "heading", "codeBlock"].iter().any(|it| self.is(it)) {
            self.open.push(Open { loose: true, ..Open::new("paragraph", Value::Null) });
        }
        self.add(node);
    }

    fn text(&mut self, said: &str) {
        if said.is_empty() {
            return;
        }
        self.said += 1;
        // One of each kind. Code goes with nothing but a link.
        let mut marks: Vec<Value> = Vec::new();
        let code = self.marks.iter().any(|it| it["type"] == "code");
        for mark in &self.marks {
            let fits = !code || mark["type"] == "code" || mark["type"] == "link";
            if fits && !self.is("codeBlock") && marks.iter().all(|it| it["type"] != mark["type"]) {
                marks.push(mark.clone());
            }
        }
        let mut node = json!({ "type": "text", "text": said });
        if !marks.is_empty() {
            node["marks"] = marks.into();
        }
        let last = self.open.last_mut().and_then(|it| it.content.last_mut());
        if let Some(last) = last.filter(|it| it["type"] == "text" && it["marks"] == node["marks"])
            && let Value::String(before) = &mut last["text"]
        {
            before.push_str(said);
            return;
        }
        self.word(node);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(content: Value) -> Value {
        json!({ "version": 1, "type": "doc", "content": content })
    }

    fn said(text: &str) -> Value {
        json!({ "type": "text", "text": text })
    }

    fn with(text: &str, marks: Value) -> Value {
        json!({ "type": "text", "text": text, "marks": marks })
    }

    fn paragraph(content: Value) -> Value {
        json!({ "type": "paragraph", "content": content })
    }

    /// One text in both spellings.
    #[test]
    fn a_text_goes_to_jira_and_comes_back() {
        let markdown = "# Steps\n\nOpen **the** *app* with `a|b` and [look](<https://a.org/x?y=(1)>).\n\n\
            1. One\n   - Part\n\n     More\n2. Two\n\n```rust\nfn main() {}\n```\n\n> Said\n\n---\n\n\
            | A | B |\n| --- | --- |\n| 1 | **2** |";
        let link = json!([{ "type": "link", "attrs": { "href": "https://a.org/x?y=(1)" } }]);
        let cell = |kind: &str, content: Value| json!({ "type": kind, "content": [paragraph(content)] });
        let part = json!({ "type": "listItem", "content": [paragraph(json!([said("Part")])), paragraph(json!([said("More")]))] });
        let document = doc(json!([
            { "type": "heading", "attrs": { "level": 1 }, "content": [said("Steps")] },
            paragraph(json!([
                said("Open "),
                with("the", json!([{ "type": "strong" }])),
                said(" "),
                with("app", json!([{ "type": "em" }])),
                said(" with "),
                with("a|b", json!([{ "type": "code" }])),
                said(" and "),
                with("look", link),
                said("."),
            ])),
            { "type": "orderedList", "content": [
                { "type": "listItem", "content": [paragraph(json!([said("One")])), { "type": "bulletList", "content": [part] }] },
                { "type": "listItem", "content": [paragraph(json!([said("Two")]))] },
            ] },
            { "type": "codeBlock", "attrs": { "language": "rust" }, "content": [said("fn main() {}")] },
            { "type": "blockquote", "content": [paragraph(json!([said("Said")]))] },
            { "type": "rule" },
            { "type": "table", "content": [
                { "type": "tableRow", "content": [cell("tableHeader", json!([said("A")])), cell("tableHeader", json!([said("B")]))] },
                { "type": "tableRow", "content": [
                    cell("tableCell", json!([said("1")])),
                    cell("tableCell", json!([with("2", json!([{ "type": "strong" }]))])),
                ] },
            ] },
        ]));
        assert_eq!(write(markdown), document);
        assert_eq!(read(&document), markdown);
    }

    #[test]
    fn in_a_list_there_is_only_what_jira_takes_there() {
        let item = |content: Value| json!({ "type": "bulletList", "content": [{ "type": "listItem", "content": content }] });
        let written = write("- # Big\n\n  > Said\n\n  ---\n- [x] Done");
        let done = json!({ "type": "listItem", "content": [paragraph(json!([said("[x] Done")]))] });
        let mut list = item(json!([paragraph(json!([said("Big")])), paragraph(json!([said("Said")]))]));
        list["content"].as_array_mut().unwrap().push(done);
        assert_eq!(written, doc(json!([list])));
        let empty = json!({ "type": "paragraph" });
        assert_eq!(write("- "), doc(json!([item(json!([empty]))])));
        assert_eq!(write("```\n```"), doc(json!([{ "type": "codeBlock" }])));
        assert_eq!(write(""), doc(json!([])));
    }

    #[test]
    fn marks_come_once_and_an_image_is_a_link() {
        let link = |to: &str| json!([{ "type": "link", "attrs": { "href": to } }]);
        assert_eq!(write("![](a.png)"), doc(json!([paragraph(json!([with("a.png", link("a.png"))]))])));
        assert_eq!(write("![Shot](a.png)"), doc(json!([paragraph(json!([with("Shot", link("a.png"))]))])));
        let strong = json!([{ "type": "strong" }]);
        assert_eq!(write("**a __b__**"), doc(json!([paragraph(json!([with("a b", strong)]))])));
        let code = json!([{ "type": "code" }]);
        assert_eq!(write("**`c`**"), doc(json!([paragraph(json!([with("c", code)]))])));
    }

    #[test]
    fn what_was_written_as_text_stays_text() {
        let read = |content: Value| read(&doc(json!([paragraph(content)])));
        assert_eq!(read(json!([said("# no *heading* in a_b _c_")])), "\\# no \\*heading\\* in a_b \\_c\\_");
        assert_eq!(read(json!([said("1. no list")])), "1\\. no list");
        assert_eq!(read(json!([with(" b ", json!([{ "type": "strong" }])), said("c")])), " **b** c");
        assert_eq!(read(json!([with("a`b", json!([{ "type": "code" }]))])), "``a`b``");
        assert_eq!(read(json!([said("a"), { "type": "hardBreak" }, said("- b")])), "a\\\n\\- b");
    }

    #[test]
    fn what_markdown_lacks_is_named() {
        let of = |node: Value| read(&doc(json!([node])));
        let inline = |node: Value| of(paragraph(json!([node])));
        assert_eq!(inline(json!({ "type": "mention", "attrs": { "id": "1", "text": "@Ada" } })), "@Ada");
        assert_eq!(
            inline(json!({ "type": "date", "attrs": { "timestamp": "1797757392000" } })),
            "2026-12-20"
        );
        assert_eq!(
            inline(json!({ "type": "inlineCard", "attrs": { "url": "https://a.org" } })),
            "https://a.org"
        );
        let media = json!({ "type": "media", "attrs": { "type": "file", "id": "1", "alt": "shot.png" } });
        assert_eq!(of(json!({ "type": "mediaSingle", "content": [media] })), "*shot.png*");
        let task =
            |state: &str| json!({ "type": "taskItem", "attrs": { "state": state }, "content": [said("it")] });
        assert_eq!(
            of(json!({ "type": "taskList", "content": [task("DONE"), task("TODO")] })),
            "- [x] it\n- [ ] it"
        );
        let panel = json!({ "type": "panel", "content": [paragraph(json!([said("a")])), paragraph(json!([said("b")]))] });
        assert_eq!(of(panel), "> a\n>\n> b");
        assert_eq!(read(&Value::Null), "");
        assert_eq!(read(&json!("old")), "old");
    }
}
