//! The row above a file: where it is, and what can be done with it.

use std::time::Duration;

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size, sign_toggle};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Tx, icon, row, text};
use rune_kit::{Menu, MenuItem, Placement};

use crate::habits::Reads;
use crate::view::{Access, Programs};
use crate::{Browser, Marking, crumbs};

/// So long a sign says that something was copied.
const COPIED: f64 = 1.5;
/// So long nothing else has to be marked until something can be done with it.
const SETTLES: f64 = 0.15;

impl Browser {
    fn copy(&mut self, tx: &mut Tx) {
        let Some(text) = self.opened_text() else { return };
        tx.copy(text.to_owned());
        self.copied = Some(tx.clock() + COPIED);
        tx.wake_after(Duration::from_secs_f64(COPIED));
    }

    /// Whether something is over now. To be asked whenever the window wakes up.
    pub fn poll(&mut self, now: f64) -> bool {
        let done = matches!(self.marking, Marking::Going(until) if until <= now + 0.01);
        if done {
            self.marking = Marking::Done;
        }
        self.copied.take_if(|it| *it <= now + 0.01).is_some() | done
    }

    /// Something else is marked, and maybe the pointer goes on.
    pub(crate) fn marks_on(&mut self, tx: &mut Tx) {
        self.marking = Marking::Going(tx.clock() + SETTLES);
        tx.wake_after(Duration::from_secs_f64(SETTLES));
    }
}

pub(crate) fn bar<S: 'static>(
    state: &S,
    look: &Look,
    access: Access<S>,
    programs: Option<&Programs<'_>>,
    layer: &mut Vec<El>,
) -> El {
    let (theme, texts, write) = (&look.theme, look.texts, access.write);
    let browser = (access.read)(state);
    let open = browser.open.as_deref();
    let page = open.and_then(|it| browser.texts.get(it));
    let rendered = browser.is_rendered();
    let sign = |glyph: &'static Icon, said: &str| {
        Button::sign(glyph, said).kind(Kind::GhostMuted).size(Size::Sm).sign_size(14.0).help(said).face(look)
    };
    // Where it cannot be drawn there is only the text.
    let drawn = |path: &str| {
        let page = page.filter(|_| browser.reads() == Some(Reads::Picture));
        page.is_none_or(|it| {
            (access.picture)(state, path, &it.version).is_some_and(|it| it.error().is_none())
        })
    };
    let turn = browser.reads().filter(|_| open.is_some_and(drawn)).map(|it| {
        let (source, reads) = match it {
            Reads::Markdown => (texts.show_markdown_source, texts.show_markdown),
            Reads::Diagram => (texts.show_diagram_source, texts.show_rendered_diagram),
            Reads::Page => (texts.show_html_source, texts.show_page),
            Reads::Notebook => (texts.show_source, texts.show_notebook),
            Reads::Table(_) => (texts.show_source, texts.show_table),
            Reads::Picture => (texts.show_source, texts.show_picture),
        };
        let (glyph, said) = if rendered { (&icons::CODE_XML, source) } else { (&icons::EYE, reads) };
        sign_toggle(look, glyph, said, rendered, move |state: &mut S| write(state).render(!rendered))
            .key("rendered")
    });
    let wraps = browser.wrap.unwrap_or(look.wrap);
    let wrap = page.filter(|_| !rendered).map(|_| {
        let said = if wraps { texts.no_wrap_file } else { texts.wrap_file };
        sign_toggle(look, &icons::TEXT_WRAP, said, wraps, move |state: &mut S| {
            write(state).wrap = Some(!wraps);
        })
        .key("wrap")
    });
    let copy = page.map(|_| {
        let (glyph, said) = match browser.copied {
            Some(_) => (&icons::CHECK, texts.path_copied),
            None => (&icons::COPY, texts.copy_contents),
        };
        sign(glyph, said).key("copy").on_press(move |state: &mut S, tx: &mut Tx| write(state).copy(tx))
    });
    let browsed = |it: &&str| {
        let name = it.to_ascii_lowercase();
        [".html", ".htm", ".pdf"].iter().any(|end| name.ends_with(end))
    };
    let browse = open.filter(browsed).zip(access.browse).map(|(path, browse)| {
        let path = path.to_owned();
        sign(&icons::EARTH, texts.open_in_preview)
            .key("browse")
            .on_press(move |state: &mut S, tx: &mut Tx| browse(state, &path, tx))
    });
    let keep = open.zip(access.keep_copy).map(|(path, keep)| {
        let path = path.to_owned();
        sign(&icons::DOWNLOAD, texts.save_file)
            .key("keep")
            .on_press(move |state: &mut S, tx: &mut Tx| keep(state, &path, tx))
    });
    let tree = open.filter(|it| !crumbs::is_foreign(it)).map(|_| {
        let shown = !browser.habits.alone;
        let said = if shown { texts.hide_explorer } else { texts.show_explorer };
        sign_toggle(look, &icons::FOLDER_TREE, said, shown, move |state: &mut S| {
            write(state).habits.alone = shown;
        })
        .key("explorer")
    });
    let leaving = browser.leaving.then(|| {
        text(texts.tab_leaves)
            .key("leaving")
            .font(font::SMALL)
            .color(theme.muted)
            .live_region(rune::LiveRegion::Polite)
    });
    let way = crumbs::way(browser, &(access.project)(state), look, access, layer);
    let open_in = open.zip(programs).map(|(_, it)| open_in(browser, look, access, it, layer));
    row()
        .key("file-bar")
        .w_full()
        .h(40.0)
        .pb(12.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .child(way)
        .children(leaving)
        .children(open_in)
        .children(turn)
        .children(wrap)
        .children(copy)
        .children(browse)
        .children(keep)
        .children(tree)
}

/// Opens the file elsewhere, with a way to choose where.
fn open_in<S: 'static>(
    browser: &Browser,
    look: &Look,
    access: Access<S>,
    programs: &Programs<'_>,
    layer: &mut Vec<El>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let usual = programs.usual;
    let part = |key: &str, wide: f32, said: &str| {
        row()
            .key(key.to_owned())
            // Over the border too, so that it is large enough to hit.
            .size(wide, size::TARGET)
            .my(-1.0)
            .center()
            .role("button")
            .label(said.to_owned())
            .help(said.to_owned())
            .cursor(Cursor::Pointer)
            .hover_fill(t.accent)
            .keeps_focus()
    };
    let first = part("preferred", 25.0, texts.open_preferred)
        .ml(-1.0)
        .radius(7.0)
        .child((programs.sign)(usual, 14.0))
        .on_press(move |state: &mut S, tx: &mut Tx| {
            let Some(path) = (access.read)(state).open.clone() else { return };
            (access.open_with)(state, &path, usual, tx);
        });
    let arrow = icon(&icons::CHEVRON_DOWN, 16.0).color(t.muted_foreground).a11y_hidden();
    let menu = Menu::new("open-in")
        .label(texts.choose_editor)
        .trigger(part("choose", size::TARGET, texts.choose_editor).mr(-1.0).radius(7.0).child(arrow))
        .placement(Placement::BottomEnd)
        .open_state(&browser.menu, move |state: &mut S| &mut (access.write)(state).menu);
    let menu = entries(browser.open.as_deref().unwrap_or_default(), look, access, programs)
        .into_iter()
        .fold(menu, |menu, it| menu.item(it));
    row()
        .key("open-in-group")
        .h(24.0)
        .center_y()
        .radius(8.0)
        .fill(crucible_kit::ground(look))
        .border(1.0, t.input)
        .shadow(1.0, 2.0, rune::Color::BLACK.alpha(0.05))
        .role("group")
        .label(texts.open_in_editor)
        .child(first)
        .child(rune::el().key("between").size(1.0, 22.0).fill(t.input))
        .child(menu.build(&look.theme.kit, layer))
}

/// Everything a file can be opened with, and its folder.
pub(crate) fn entries<S: 'static>(
    path: &str,
    look: &Look,
    access: Access<S>,
    programs: &Programs<'_>,
) -> Vec<MenuItem> {
    let texts = look.texts;
    let opens = |with: Option<usize>, name: &str, key: String| {
        let path = path.to_owned();
        MenuItem::new(name)
            .key(key)
            .lead((programs.sign)(with, 14.0))
            .on_select_tx(move |state: &mut S, tx| (access.open_with)(state, &path, with, tx))
    };
    let mut all: Vec<_> = programs
        .names
        .iter()
        .enumerate()
        .map(|(at, name)| opens(Some(at), name, format!("program-{at}")))
        .collect();
    all.push(opens(None, texts.usual_program, "usual".to_owned()));
    let path = path.to_owned();
    all.push(
        MenuItem::new(texts.show_in_folder)
            .key("reveal")
            .icon(&icons::FOLDER_OPEN)
            .on_select_tx(move |state: &mut S, tx| (access.reveal)(state, &path, tx)),
    );
    all
}
