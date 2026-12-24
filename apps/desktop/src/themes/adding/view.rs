//! The dialog for it, with the measures of DevBench, see THIRD_PARTY_NOTICES.md.

use std::path::PathBuf;

use crucible_kit::{Button, Kind, Look, Size, Sunk, Texts};
use crucible_theme::{Named, font, icons, size};
use rune::{Color, El, ScrollSpec, Span, TextStyle, Tx, col, row, text};
use rune_kit::{Dialog, TextArea, TextAreaMetrics};

use super::json::{self, Part};
use super::{Adding, Twins};
use crate::app::App;
use crate::reason::own;
use crate::themes::search::{fault, or_a_file, question, section};
use crate::themes::{self, Choice};

const WIDTH: f32 = 768.0;
const FAULTS: &str = "faults";
/// The text of a theme, which is much longer than what is seen of it.
const JSON: f32 = 176.0;
/// How such a file begins.
const LIKE: &str =
    "{\n  \"version\": 1,\n  \"name\": \"Aurora\",\n  \"appearance\": \"light\",\n  \"colors\": { ... }\n}";

/// In a window that is `wide` points wide.
pub fn dialog(app: &App, adding: &Adding, look: &Look, wide: f32, layer: &mut Vec<El>) {
    let (t, texts) = (&look.theme.t, look.texts);
    let title = text(texts.add_a_theme).key("title").font(font::DIALOG).color(t.foreground).role("heading");
    let close = Button::sign(&icons::X, texts.close).kind(Kind::Ghost).build(look, leave).key("close").pin(
        None,
        Some(8.0),
        Some(8.0),
        None,
    );
    let body = match &adding.twins {
        Some(twins) => asked(twins, look),
        None => {
            let room = (wide - 2.0 * size::DIALOG_MARGIN).min(WIDTH) - 48.0;
            let search = section(app, &adding.search, look, room, layer);
            col().w_full().gap(16.0).child(search).child(or_a_file(look)).child(files(app, adding, look))
        }
    };
    let faults = (!adding.faults.is_empty()).then(|| {
        let said = adding.faults.iter().map(|(file, fault)| match file {
            Some(file) => format!("{file}: {}", fault.said(texts)),
            None => fault.said(texts),
        });
        let words = said.collect::<Vec<_>>().join("; ");
        fault(&words, look).key(FAULTS)
    });
    let body = col().w_full().px(24.0).pt(4.0).pb(24.0).gap(16.0).child(body).children(faults);
    let body = col().key("body").w_full().min_h(0.0).shrink().scroll(ScrollSpec::default()).child(body);
    let head = row().key("head").w_full().px(24.0).pt(24.0).pb(12.0).child(title);
    let dialog = Dialog::new("add-theme", texts.add_a_theme)
        .header(false)
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(WIDTH)
        .fit()
        .on_close(leave)
        .child(col().w_full().min_h(0.0).shrink().child(head).child(body).child(close));
    crate::sheet::over(dialog, look, layer);
    question(&adding.search, look, layer);
}

fn leave(app: &mut App) {
    app.themes.adding = None;
}

fn take(app: &mut App, files: &[PathBuf], texts: &Texts, tx: &mut Tx) {
    app.take_theme_files(files, texts);
    // A small window does not show the foot of the dialog.
    tx.scroll_into_view(FAULTS);
}

fn files(app: &App, adding: &Adding, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let share = |it: Color, share: f32| it.alpha(it.a * share);
    let choose = Button::new(texts.choose_files)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .glyph(&icons::DOWNLOAD)
        .build(look, move |_: &mut App, tx: &mut Tx| {
            tx.open_files(themes::json(), move |app: &mut App, chosen, tx| match chosen {
                Ok(files) => take(app, &files.unwrap_or_default(), texts, tx),
                Err(error) => app.problem = Some(own(&error)),
            });
        })
        .key("choose");
    let about = adding.file.as_deref().unwrap_or(texts.drop_theme_files);
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .child(text(texts.theme_file).font(font::UI_MEDIUM).color(t.foreground))
        .child(text(about.to_owned()).key("file").font(font::SMALL).color(t.muted_foreground).truncate());
    let (edge, fill) = if adding.over {
        (t.ring, share(t.accent, 0.2))
    } else {
        (share(t.border, 0.8), share(t.muted, 0.2))
    };
    let place = row()
        .key("place")
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .center_y()
        .radius(size::CARD_RADIUS)
        .fill(fill)
        .border(1.0, edge)
        .border_dash(3.0, 3.0)
        .on_drop_files(move |app: &mut App, files, tx| take(app, files, texts, tx))
        .on_drop_hover_within(|app: &mut App, over, _| {
            if let Some(adding) = &mut app.themes.adding {
                adding.over = over;
            }
        })
        .child(words)
        .child(choose);
    let cancel = Button::new(texts.cancel).kind(Kind::Ghost).build(look, leave).key("cancel");
    let add = Button::new(texts.add_theme)
        .kind(Kind::Main)
        .glyph(&icons::PLUS)
        .enabled(!adding.json.text.trim().is_empty())
        .build(look, move |app: &mut App, tx: &mut Tx| {
            app.take_theme(texts);
            tx.scroll_into_view(FAULTS);
        })
        .key("add");
    col()
        .key("files")
        .w_full()
        .gap(16.0)
        .child(place)
        .child(
            col()
                .key("text")
                .w_full()
                .gap(8.0)
                .child(text(texts.theme_json).font(font::UI_MEDIUM).color(t.foreground))
                .child(field(app, adding, look)),
        )
        .child(row().key("buttons").w_full().gap(8.0).justify_end().child(cancel).child(add))
}

/// Where the text of a theme is written or pasted.
fn field(app: &App, adding: &Adding, look: &Look) -> El {
    let t = &look.theme.t;
    let usual = app.theme_of(look.theme.dark) == Choice::Named(Named::Crucible);
    let ink = |part| match (part, usual) {
        (Part::Name, true) => Color::srgb(0x155dfc),
        (Part::String, true) => Color::srgb(0x009966),
        (Part::Number, true) => Color::srgb(0xe17100),
        (Part::Word, true) => Color::srgb(0x7f22fe),
        (Part::Name, false) => t.ring,
        (Part::String, false) => t.primary,
        (Part::Number, false) => t.secondary_foreground,
        (Part::Word, false) => t.accent_foreground,
    };
    let parts = json::parts(&adding.json.text).into_iter();
    let inks: Vec<Span> = parts.map(|(at, part)| Span::new(at.start, at.end).color(ink(part))).collect();
    let mut kit = look.theme.kit.clone();
    let style = TextStyle { size: 12.0, ..font::CODE }.lh(20.0);
    kit.metrics.text_area = Some(TextAreaMetrics { style, padding: 12.0 });
    TextArea::new(&adding.json)
        .label(look.texts.theme_json)
        .placeholder(LIKE)
        .width(None)
        .rows((JSON / 20.0) as usize)
        .max_height(JSON)
        .return_inserts_newline(true)
        .spans(inks)
        .on_edit_opt(|app: &mut App| app.themes.adding.as_mut().map(|it| &mut it.json))
        .on_change(|app: &mut App, _| {
            if let Some(adding) = &mut app.themes.adding {
                adding.faults.clear();
            }
        })
        .build(&kit)
        .sunk(look)
        .key("json")
}

/// Whether those that are there already are replaced or stay.
fn asked(twins: &Twins, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let names = twins.themes.iter().map(|it| it.name.as_str()).collect::<Vec<_>>().join(", ");
    let about = col()
        .key("about")
        .w_full()
        .padding(12.0)
        .gap(4.0)
        .radius(size::CARD_RADIUS)
        .fill(t.muted.alpha(t.muted.a * 0.2))
        .border(1.0, t.border.alpha(t.border.a * 0.7))
        .child(text(texts.already_installed).font(font::UI_MEDIUM).color(t.foreground))
        .child(text(names).key("names").font(font::SMALL).color(t.muted_foreground).wrap());
    let button = |key: &'static str, said, kind, press: fn(&mut App)| {
        Button::new(said).kind(kind).size(Size::Sm).build(look, press).key(key)
    };
    let back = |app: &mut App| {
        if let Some(adding) = &mut app.themes.adding {
            adding.twins = None;
        }
    };
    let buttons = row()
        .key("buttons")
        .w_full()
        .gap(8.0)
        .flex_wrap()
        .child(button("update", texts.update_existing, Kind::Main, |app| app.settle_twins(true)))
        .child(button("both", texts.keep_both, Kind::Outline, |app| app.settle_twins(false)))
        .child(button("back", texts.back, Kind::Ghost, back))
        .child(button("cancel", texts.cancel, Kind::Ghost, leave));
    col().key("twins").w_full().gap(12.0).child(about).child(buttons)
}
