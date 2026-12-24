//! Drafts put aside for later. They belong to no thread, so one can be taken up anywhere.

use std::time::Duration;

use crucible_kit::{KeepsFocus, Kind, Look, Size};
use crucible_proto::{Attachment, Reason, ThreadId, Time};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Key, KeyEvent, ScrollSpec, Spring, Tx, col, el, icon, row, text};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::attach::shown;
use crate::menus;
use crate::overview::ago;
use crate::toasts::Tone;

const MOST: usize = 100;
const LINE: f32 = size::TARGET;
/// How much of the list shows without scrolling.
const HEIGHT: f32 = 384.0;
/// So many images of a draft are shown in its line.
const IMAGES: usize = 3;
/// So long its sign is lit once something has come, in milliseconds.
const LIT: Time = 700;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stashed {
    pub text: String,
    pub files: Vec<Attachment>,
    /// The other computer the files are on.
    pub place: Option<String>,
    pub at: Time,
}

#[derive(Default)]
pub struct Stash {
    /// The latest first.
    pub kept: Vec<Stashed>,
    /// The thread and the draft it was opened over. It closes once either is another.
    open: Option<(Option<ThreadId>, String)>,
    pointed: usize,
    /// Until when its sign is lit, as something has just come.
    pub lit: Option<Time>,
}

impl App {
    pub fn stash_open(&self) -> bool {
        let over = self.stash.open.as_ref();
        over.is_some_and(|it| it.0 == self.open && it.1 == self.written_text()) && !self.offers_anything()
    }

    pub fn toggle_stash(&mut self) {
        let open = !self.stash_open();
        self.stash.open = open.then(|| (self.open, self.written_text()));
        self.stash.pointed = 0;
    }

    /// Puts the draft aside. Without one it brings back the only one there is, or shows what there is.
    pub fn stash_draft(&mut self, tx: &mut Tx) {
        if self.question().is_some() {
            return self.toggle_stash();
        }
        if !self.waiting_keys().is_empty() {
            let texts = self.texts(self.language.as_deref());
            return self.say(texts.keys_not_stashed.to_owned(), None, Tone::Warning);
        }
        // An image that is still on its way would stay behind.
        if self.attaching() {
            return;
        }
        let text = self.written_text().trim_end().to_owned();
        let files = self.attached().to_vec();
        if text.trim().is_empty() && files.is_empty() {
            if self.stash.kept.len() == 1 && !self.stash_open() {
                self.unstash(0, tx);
            } else {
                self.toggle_stash();
                self.write(tx);
            }
            return;
        }
        if self.stash.kept.len() >= MOST {
            self.problem = Some(Reason::StashFull.into());
            return;
        }
        let away = self.elsewhere().map(|it| it.address.to_string());
        let place = away.filter(|_| !files.is_empty());
        let now = (self.clock)();
        self.stash.kept.insert(0, Stashed { text, files, place, at: now });
        self.stash.lit = Some(now + LIT);
        tx.wake_after(Duration::from_millis(LIT));
        self.stash.open = None;
        self.recalled = None;
        self.attached.remove(&self.open);
        self.rewrite("");
        if let Some(thread) = self.open {
            self.drop_changed(thread);
        }
        self.write(tx);
    }

    /// Goes on with one of them, below what is written already.
    pub fn unstash(&mut self, at: usize, tx: &mut Tx) {
        // An answer to a question is no place for it.
        if self.question().is_some() {
            return;
        }
        let Some(it) = self.stash.kept.get(at) else { return };
        if !it.files.is_empty() && it.place.as_deref() != self.elsewhere().map(|it| &*it.address) {
            self.problem = Some(Reason::OtherMachine.into());
            return;
        }
        let it = self.stash.kept.remove(at);
        let written = self.written_text();
        let text = match (written.trim().is_empty(), it.text.is_empty()) {
            (_, true) => written,
            (true, false) => it.text,
            (false, false) => format!("{}\n\n{}", written.trim_end(), it.text),
        };
        self.stash.open = None;
        self.rewrite(text);
        for file in it.files {
            self.add(self.open, file);
        }
        self.write(tx);
    }

    /// Says whether its sign goes back to how it always is.
    pub fn keep_stash(&mut self, now: Time, tx: &mut Tx) -> bool {
        if let Some(until) = self.stash.lit.filter(|it| *it > now) {
            tx.wake_after(Duration::from_millis(until - now));
        }
        self.stash.lit.take_if(|it| *it <= now).is_some()
    }

    fn drop_stashed(&mut self, at: usize) {
        if at < self.stash.kept.len() {
            self.stash.kept.remove(at);
        }
        self.stash.pointed = self.stash.pointed.min(self.stash.kept.len().saturating_sub(1));
        if self.stash.kept.is_empty() {
            self.stash.open = None;
        }
    }

    /// While it is open the field leaves these keys to it.
    pub fn stash_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if !self.stash_open() {
            return false;
        }
        let mods = key.mods;
        let alone = !mods.shift && !mods.alt && !mods.cmd && !mods.ctrl;
        let count = self.stash.kept.len();
        match key.key {
            Key::Escape => self.stash.open = None,
            _ if count == 0 => return false,
            Key::Down if alone => self.stash.pointed = (self.stash.pointed + 1) % count,
            Key::Up if alone => self.stash.pointed = (self.stash.pointed + count - 1) % count,
            Key::Enter if alone => self.unstash(self.stash.pointed, tx),
            Key::Backspace if (mods.cmd || mods.ctrl) && !mods.shift && !mods.alt => {
                self.drop_stashed(self.stash.pointed);
            }
            _ => return false,
        }
        if matches!(key.key, Key::Up | Key::Down) {
            tx.scroll_into_view(line_key(self.stash.pointed));
        }
        true
    }
}

fn line_key(at: usize) -> String {
    format!("stashed-{at}")
}

/// At the right end of the pill as long as there is something. How many there are says it.
pub fn badge(app: &App, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let count = app.stash.kept.len();
    let lit = app.stash.lit.is_some();
    let ink = if lit { t.foreground } else { t.muted_foreground };
    let says = texts.open_stash.replace("{}", &count.to_string());
    (count > 0).then(|| {
        row()
            .key("stash")
            .h(crate::pill::HIGH)
            .px(12.0)
            .gap(4.0)
            .center_y()
            .radius(crate::pill::HIGH / 2.0)
            .role("button")
            .label(says.clone())
            .help(says)
            .expanded(app.stash_open())
            .fill(t.foreground.alpha(if lit { 0.12 } else { 0.0 }))
            .motion(Spring::new(0.4, 0.0))
            .hover(t.foreground.alpha(0.05))
            .cursor(Cursor::Pointer)
            .focusable(true)
            .focus_ring(2.0, -2.0, look.focus)
            .keeps_focus()
            .child(icon(&icons::BOOKMARK, 12.0).key("sign").color(ink).a11y_hidden())
            .child(text(count.to_string()).key("count").font(font::even(font::TINY_MEDIUM)).color(ink))
            .on_press(|app: &mut App, tx: &mut Tx| {
                app.toggle_stash();
                app.write(tx);
            })
    })
}

/// The list, on the card the menus of the field have.
pub fn card(app: &App, look: &Look, field: &str, width: f32) -> Option<El> {
    if !app.stash_open() {
        return None;
    }
    let (t, texts) = (&look.theme.t, look.texts);
    let down = icon(&icons::CHEVRON_DOWN, 14.0).color(t.muted_foreground).a11y_hidden();
    let head = row()
        .key("head")
        .w_full()
        .h(LINE)
        .center_y()
        .gap(4.0)
        .radius(size::MESSAGE_RADIUS - 4.0)
        .role("button")
        .label(texts.close_stash)
        .expanded(true)
        .hover(t.foreground.alpha(0.05))
        .cursor(Cursor::Pointer)
        .keeps_focus()
        .child(sign(&icons::BOOKMARK, look))
        .child(text(texts.stash).key("name").font(font::SMALL).color(t.muted_foreground).grow(1.0))
        .child(number(app.stash.kept.len(), look))
        .child(row().key("down").size(LINE, LINE).center().child(down))
        .on_press(App::toggle_stash);
    let empty = app.stash.kept.is_empty().then(|| {
        let said = match app.shortcuts.said(crate::shortcuts::Shortcut::Stash, texts) {
            Some(keys) => format!("{} {}", texts.nothing_stashed, texts.how_to_stash.replace("{}", &keys)),
            None => texts.nothing_stashed.to_owned(),
        };
        let said = text(said).key("empty").font(font::SMALL).color(t.muted_foreground).wrap();
        row().key("none").w_full().min_h(LINE).pl(LINE + 4.0).center_y().child(said)
    });
    let lines = app.stash.kept.iter().enumerate().map(|(at, it)| line(app, look, it, at));
    let list = col()
        .key("list")
        .w_full()
        .max_h(HEIGHT)
        .min_h(0.0)
        .shrink()
        .gap(1.0)
        .role("listbox")
        .label(texts.stashed_prompts)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(24.0)
        .children(empty)
        .children(lines);
    let inside = col().key("stashed").w_full().min_h(0.0).shrink().padding(4.0).child(head).child(list);
    Some(menus::on_top(look, field, width, inside))
}

fn line(app: &App, look: &Look, it: &Stashed, at: usize) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let pointed = app.stash.pointed == at;
    let said = said(it, look);
    let delete = crucible_kit::Button::sign(&icons::X, texts.delete_stashed)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, move |app: &mut App| app.drop_stashed(at))
        .key("delete")
        .keeps_focus();
    let images = it.files.iter().filter(|it| it.image);
    let images: Vec<_> = images.take(IMAGES).map(|it| shown(app, look, it, 16.0)).collect();
    let files = it.files.iter().filter(|it| !it.image).count();
    let files = (files > 0).then(|| {
        let sign = icon(&icons::FILE, 12.0).color(t.muted_foreground).a11y_hidden();
        let count = text(files.to_string()).font(font::even(font::SMALL)).color(t.muted_foreground);
        row().key("files").gap(4.0).center_y().child(sign).child(count)
    });
    let when = text(ago(it.at, app.now, texts)).key("when").font(font::even(font::SMALL));
    let named = texts.restore_stashed.replace("{}", &said);
    let line = row()
        .key(line_key(at))
        .w_full()
        .h(LINE)
        .gap(4.0)
        .center_y()
        .radius(4.0)
        .role("option")
        .label(named)
        .a11y_selected(pointed)
        .cursor(Cursor::Pointer)
        .keeps_focus()
        .on_pointer_move_local(move |app: &mut App, _, _| app.stash.pointed = at)
        .child(sign(&icons::FILE_TEXT, look))
        .child(
            text(said)
                .key("said")
                .font(font::SMALL)
                .color(t.foreground.alpha(0.8))
                .truncate()
                .w(0.0)
                .grow(1.0),
        )
        .children((!images.is_empty()).then(|| row().key("images").gap(2.0).center_y().children(images)))
        .children(files)
        .child(when.color(t.muted_foreground))
        .child(delete)
        .on_press(move |app: &mut App, tx: &mut Tx| app.unstash(at, tx));
    if pointed { line.fill(look.theme.calm.rest) } else { line }
}

/// The draft in one line, or how many files it is made of.
fn said(it: &Stashed, look: &Look) -> String {
    let words = it.text.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() { (look.texts.only_attached)(it.files.len()) } else { words }
}

fn sign(glyph: &'static Icon, look: &Look) -> El {
    let sign = icon(glyph, 12.0).color(look.theme.t.muted_foreground).a11y_hidden();
    row().key("sign").size(LINE, LINE).center().child(sign)
}

fn number(count: usize, look: &Look) -> El {
    let count = text(count.to_string()).font(font::even(font::SMALL_MEDIUM));
    el().key("count")
        .w(LINE)
        .child(row().w_full().justify_center().child(count.color(look.theme.t.muted_foreground)))
}
