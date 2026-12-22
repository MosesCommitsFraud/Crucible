//! Notebooks of Jupyter with what was saved in them. Nothing of them is run. How they are read is after DevBench, see
//! THIRD_PARTY_NOTICES.md.

use std::cell::RefCell;
use std::sync::Arc;

use crucible_kit::{Button, Kind, Look, Size, no_preview};
use crucible_proto::Blob;
use crucible_theme::font;
use rune::{El, ScrollSpec, SurfaceFit, TextEdit, Tx, col, el, row, text};
use rune_kit::CodeEditor;
use serde_json::Value;

use crate::view::Access;

const MOST_CELLS: usize = 500;
const MOST_OUTPUTS: usize = 100;
const LONGEST_TEXT: usize = 256_000;
const LONGEST_IMAGE: usize = 4 * 1024 * 1024;
/// So many cells are shown at first, and with each step.
const STEP: usize = 20;
const IMAGES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
/// The highest a text of code and an image are.
const HIGH: (f32, f32) = (360.0, 384.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    Other,
    LongCell,
    ManyOutputs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sort {
    Markdown,
    Code,
    Raw,
}

enum Output {
    Text(String),
    Image(Arc<[u8]>),
}

struct Cell {
    sort: Sort,
    source: TextEdit,
    outputs: Vec<Output>,
}

pub(crate) struct Notebook {
    language: String,
    cells: Vec<Cell>,
}

/// A notebook with its path and the revision of its text.
type Read = (String, u64, Result<Notebook, Why>);

/// The last file that was read.
#[derive(Default)]
pub(crate) struct Kept {
    last: RefCell<Option<Read>>,
    /// How many more cells the user wants to see.
    more: usize,
}

impl Kept {
    fn keep(&self, path: &str, revision: u64, written: &str) {
        let mut last = self.last.borrow_mut();
        if last.as_ref().is_none_or(|it| it.0 != path || it.1 != revision) {
            *last = Some((path.to_owned(), revision, Notebook::read(written)));
        }
    }

    fn source(&mut self, at: usize) -> Option<&mut TextEdit> {
        let notebook = self.last.get_mut().as_mut()?.2.as_mut().ok()?;
        Some(&mut notebook.cells.get_mut(at)?.source)
    }

    /// Another file begins with few cells.
    pub fn forget(&mut self) {
        self.more = 0;
    }
}

impl Notebook {
    fn read(written: &str) -> Result<Self, Why> {
        let all: Value = serde_json::from_str(written).map_err(|_| Why::Other)?;
        let cells = all["cells"].as_array().filter(|it| all["nbformat"] == 4 && it.len() <= MOST_CELLS);
        let (about, kernel) = (&all["metadata"], &all["metadata"]["kernelspec"]);
        let named = [&about["language_info"]["name"], &kernel["language"]];
        let named = named.into_iter().filter_map(Value::as_str).find(|it| !it.is_empty());
        let usual =
            || kernel["name"].as_str().filter(|it| it.eq_ignore_ascii_case("python3")).map(|_| "python");
        let fits = |it: &char| it.is_ascii_alphanumeric() || matches!(it, '+' | '#' | '-');
        let mut language: String =
            named.or_else(usual).unwrap_or_default().chars().filter(fits).take(40).collect();
        if language.is_empty() {
            "text".clone_into(&mut language);
        }
        let cells = cells.ok_or(Why::Other)?.iter().map(Cell::read).collect::<Result<_, _>>()?;
        Ok(Self { language, cells })
    }
}

impl Cell {
    fn read(cell: &Value) -> Result<Self, Why> {
        let sort = match cell["cell_type"].as_str() {
            Some("markdown") => Sort::Markdown,
            Some("code") => Sort::Code,
            _ => Sort::Raw,
        };
        let mut outputs = Vec::new();
        // What a program wrote piece by piece belongs together.
        let mut stream: Option<(&str, String)> = None;
        for it in cell["outputs"].as_array().into_iter().flatten() {
            let name = it["name"].as_str().filter(|_| it["output_type"] == "stream");
            if stream.as_ref().map(|it| it.0) != name
                && let Some((_, said)) = stream.take()
            {
                outputs.push(Output::Text(redrawn(&bare(&said))));
            }
            match name {
                Some(name) => stream.get_or_insert((name, String::new())).1.push_str(&joined(&it["text"])?),
                None => outputs.extend(Output::read(it)?),
            }
        }
        outputs.extend(stream.map(|it| Output::Text(redrawn(&bare(&it.1)))));
        if outputs.len() > MOST_OUTPUTS {
            return Err(Why::ManyOutputs);
        }
        outputs.retain(|it| !matches!(it, Output::Text(it) if it.trim().is_empty()));
        Ok(Self { sort, source: TextEdit::new(joined(&cell["source"])?), outputs })
    }
}

impl Output {
    fn read(output: &Value) -> Result<Option<Self>, Why> {
        let data = &output["data"];
        for sort in IMAGES {
            let written: String = written(&data[sort]).split_whitespace().collect();
            if !written.is_empty()
                && written.len() <= LONGEST_IMAGE
                && let Ok(Blob(bytes)) = serde_json::from_value(Value::String(written))
            {
                return Ok(Some(Self::Image(bytes.into())));
            }
        }
        for said in [&output["text"], &data["text/plain"], &data["text/markdown"]] {
            let said = bare(&joined(said)?);
            if !said.trim().is_empty() {
                return Ok(Some(Self::Text(said)));
            }
        }
        let frames = output["traceback"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let frames: Vec<_> = frames.map(|it| bare(it).trim_end_matches('\n').to_owned()).collect();
        let said = frames.join("\n");
        if !said.trim().is_empty() {
            return Ok(Some(Self::Text(said)));
        }
        let error = [&output["ename"], &output["evalue"]].into_iter().filter_map(Value::as_str).map(bare);
        let error: Vec<_> = error.filter(|it| !it.trim().is_empty()).collect();
        Ok((!error.is_empty()).then(|| Self::Text(error.join(": "))))
    }
}

/// Texts are written whole or as their lines.
fn written(value: &Value) -> String {
    match value {
        Value::String(it) => it.clone(),
        Value::Array(parts) => parts.iter().filter_map(Value::as_str).collect(),
        _ => String::new(),
    }
}

fn joined(value: &Value) -> Result<String, Why> {
    Some(written(value)).filter(|it| it.len() <= LONGEST_TEXT).ok_or(Why::LongCell)
}

/// Without what tells a terminal about colours, titles and the cursor.
fn bare(said: &str) -> String {
    let mut bare = String::with_capacity(said.len());
    let mut letters = said.chars().peekable();
    while let Some(it) = letters.next() {
        match it {
            '\u{1b}' => match letters.next() {
                Some('[') => {
                    letters.by_ref().find(|it| ('@'..='~').contains(it));
                }
                Some(']') => {
                    while let Some(it) = letters.next() {
                        if it == '\u{7}' || (it == '\u{1b}' && letters.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\n' | '\t' | '\r' => bare.push(it),
            it if it.is_control() => {}
            it => bare.push(it),
        }
    }
    bare
}

/// Of lines that were written over again and again, such as bars of progress, only the last is there.
fn redrawn(said: &str) -> String {
    let line = |it: &str| it.trim_end_matches('\r').rsplit('\r').next().unwrap_or_default().to_owned();
    said.split('\n').map(line).collect::<Vec<_>>().join("\n")
}

pub(crate) fn view<S: 'static>(
    state: &S,
    look: &Look,
    access: Access<S>,
    path: &str,
    (revision, source_): (u64, &str),
) -> El {
    let (t, texts, kept) = (&look.theme.t, look.texts, &(access.read)(state).notebook);
    kept.keep(path, revision, source_);
    let last = kept.last.borrow();
    let notebook = match last.as_ref().map(|it| &it.2) {
        Some(Ok(it)) => it,
        Some(Err(why)) => {
            let why = match why {
                Why::Other => texts.notebook_other,
                Why::LongCell => texts.notebook_long,
                Why::ManyOutputs => texts.notebook_outputs,
            };
            return no_preview(look, &texts.save_to_open.replacen("{}", why, 1));
        }
        None => return el(),
    };
    let count = notebook.cells.len();
    let said = format!(
        "{} · {} · {}",
        (texts.notebook_cells)(count),
        notebook.language,
        texts.file_size(source_.len() as u64)
    );
    let line = t.border.alpha(t.border.a * 0.6);
    let about = row()
        .key("about")
        .w_full()
        .px(12.0)
        .py(8.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], line)
        .role("status")
        .child(text(said).font(font::even(font::SMALL)).color(t.muted_foreground).wrap().min_w(0.0).shrink());
    let notice = row()
        .key("notice")
        .w_full()
        .px(12.0)
        .py(6.0)
        .fill(t.warning_surface)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.warning.alpha(0.2))
        .role("status")
        .child(
            text(texts.notebook_saved)
                .font(font::TINY)
                .color(t.warning_foreground)
                .wrap()
                .min_w(0.0)
                .shrink(),
        );
    let shown = STEP + kept.more;
    let cells = notebook.cells.iter().take(shown).enumerate().map(|(at, cell)| {
        view_cell(state, look, access, (&format!("{path}-{revision}-{at}"), at), cell, &notebook.language)
    });
    let empty = (count == 0).then(|| text(texts.notebook_empty).font(font::UI).color(t.muted_foreground));
    let more = (shown < count).then(|| {
        let said = (texts.notebook_more)(count - shown);
        let more = Button::new(&said).kind(Kind::Outline).size(Size::Sm);
        more.build(look, move |state: &mut S, _: &mut Tx| (access.write)(state).notebook.more += STEP)
            .key("more")
    });
    let cells = col()
        .key("cells")
        .w_full()
        .max_w(896.0)
        .px(20.0)
        .py(24.0)
        .gap(20.0)
        .children(cells)
        .children(empty)
        .children(more);
    let page = col()
        .key(format!("notebook-{path}"))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(row().key("middle").w_full().justify_center().child(cells));
    col().key("notebook").w_full().grow(1.0).min_h(0.0).child(about).child(notice).child(page)
}

fn view_cell<S: 'static>(
    state: &S,
    look: &Look,
    access: Access<S>,
    (mark, at): (&str, usize),
    cell: &Cell,
    language: &str,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let line = t.border.alpha(t.border.a * 0.6);
    let sort = match cell.sort {
        Sort::Code => language,
        Sort::Markdown => "markdown",
        Sort::Raw => "raw",
    };
    let head = row()
        .key("head")
        .w_full()
        .px(12.0)
        .py(6.0)
        .fill(t.muted.alpha(t.muted.a * 0.3))
        .border_sides([0.0, 0.0, 1.0, 0.0], line)
        .child(text(format!("{sort} · {}", at + 1)).font(font::SMALL).color(t.muted_foreground));
    let source = match cell.sort {
        _ if cell.source.text.trim().is_empty() => None,
        Sort::Markdown => {
            let said = look.markdown(&cell.source.text).key("markdown").build(&look.theme.kit);
            Some(col().key("said").w_full().px(16.0).py(12.0).child(said))
        }
        sort => Some(source(look, access, at, cell, (sort == Sort::Code).then_some(language))),
    };
    let outputs = cell.outputs.iter().enumerate().map(|(place, output)| {
        let shown = match output {
            Output::Text(said) => {
                let style = rune::TextStyle { size: 12.0, line_height: 16.0, ..look.theme.fonts.code };
                text(said.trim_end_matches('\n').to_owned())
                    .font(style)
                    .color(t.foreground)
                    .wrap()
                    .wrap_anywhere()
                    .key("text")
            }
            Output::Image(bytes) => {
                let image = (access.inline)(state, &format!("{mark}-{place}"), bytes);
                let frame = col().key("image").role("img").label(texts.notebook_output.replacen(
                    "{}",
                    &(at + 1).to_string(),
                    1,
                ));
                match image.as_ref().and_then(|it| Some((it, it.intrinsic_size()?))) {
                    Some((image, [wide, high])) if wide > 0.0 && high > 0.0 => frame
                        .w_full()
                        .max_w(wide.min(wide / high * HIGH.1))
                        .aspect_fit(wide / high)
                        .pixels_fit(image.pixels(), SurfaceFit::Fill),
                    _ => frame.h(80.0),
                }
            }
        };
        col()
            .key(format!("output-{place}"))
            .w_full()
            .padding(16.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], line)
            .child(shown)
    });
    col()
        .key(format!("cell-{at}"))
        .w_full()
        .radius(6.0)
        .border(1.0, line)
        .clip_rounded(6.0)
        .role("group")
        .label(texts.notebook_cell.replacen("{}", &(at + 1).to_string(), 1))
        .child(head)
        .children(source)
        .children(outputs)
}

/// The code of a cell, to read and to copy from.
fn source<S: 'static>(look: &Look, access: Access<S>, at: usize, cell: &Cell, language: Option<&str>) -> El {
    let theme = &look.theme;
    let code = CodeEditor::new(&cell.source)
        .plain()
        .key("code")
        .label(look.texts.notebook_cell.replacen("{}", &(at + 1).to_string(), 1))
        .language_opt(language.map(str::to_lowercase))
        .syntax_theme(theme.syntax)
        .style(theme.fonts.code)
        .wrap_anywhere(true)
        .wrap(look.wrap)
        .padding(12.0, 8.0)
        .read_only(true)
        .rows(1)
        .highlight_active_line(false)
        .highlight_matching_brackets(false)
        .on_edit_opt(move |state: &mut S| (access.write)(state).notebook.source(at))
        .build(&crate::page::numbered(theme));
    col().key("source").w_full().max_h(HIGH.0).fill(theme.code).scroll(ScrollSpec::default()).child(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(cells: &str) -> Result<Notebook, Why> {
        Notebook::read(&format!(
            r#"{{"nbformat":4,"metadata":{{"kernelspec":{{"name":"python3"}}}},"cells":[{cells}]}}"#
        ))
    }

    #[test]
    fn a_notebook_is_read_with_what_was_saved() {
        let notebook = read(
            r##"{"cell_type":"markdown","source":["# Title\n","Words"]},
            {"cell_type":"code","source":"print(1)","outputs":[
                {"output_type":"stream","name":"stdout","text":["1%\r50%\r100%\n","do"]},
                {"output_type":"stream","name":"stdout","text":"ne"},
                {"output_type":"display_data","data":{"image/png":"aGk=\n","text/plain":"a picture"}},
                {"output_type":"error","ename":"E","evalue":"v","traceback":["\u001b[0;31mE\u001b[0m\n","at 1"]},
                {"output_type":"error","ename":"E","evalue":"v","traceback":[]},
                {"output_type":"execute_result","data":{"text/plain":" "}}]}"##,
        )
        .unwrap();
        assert_eq!(notebook.language, "python");
        assert_eq!(notebook.cells[0].source.text, "# Title\nWords");
        let said = |at: usize| match &notebook.cells[1].outputs[at] {
            Output::Text(it) => it.clone(),
            Output::Image(it) => format!("{} bytes", it.len()),
        };
        assert_eq!([said(0), said(1), said(2), said(3)], ["100%\ndone", "2 bytes", "E\nat 1", "E: v"]);
        assert_eq!(notebook.cells[1].outputs.len(), 4);
    }

    #[test]
    fn what_is_no_notebook_says_so() {
        assert!(matches!(Notebook::read("{}"), Err(Why::Other)));
        assert!(matches!(Notebook::read(r#"{"nbformat":3,"cells":[]}"#), Err(Why::Other)));
        let long = "x".repeat(LONGEST_TEXT + 1);
        assert!(matches!(read(&format!(r#"{{"source":"{long}"}}"#)), Err(Why::LongCell)));
        assert_eq!(read("").unwrap().cells.len(), 0);
    }

    #[test]
    fn titles_and_colours_of_terminals_are_left_out() {
        assert_eq!(bare("\u{1b}]0;title\u{7}a\u{1b}[1;32mb\u{1b}[0m\u{8}c\u{1b}]0;t\u{1b}\\d"), "abcd");
    }
}
