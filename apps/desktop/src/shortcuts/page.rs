//! The page of the settings that says which keys do what, after T3 Code's own, see THIRD_PARTY_NOTICES.md.

use std::collections::HashMap;

use crucible_kit::{Button, Kind, Look, Size, Texts, Tone, badge, keycaps, well};
use crucible_theme::{font, icons, size};
use rune::{Chord, Color, Cursor, El, Key, KeyEvent, TextEdit, TextStyle, Tx, col, icon, row, text};
use rune_kit::{
    Combobox, ComboboxOption, ComboboxState, Menu, MenuItem, MenuState, Placement, Popover, SelectState,
    TextInput,
};

use super::rules::Rule;
use super::when::{Unreadable, When};
use super::{Area, Shortcut, Shortcuts, condition, pressed};
use crate::app::App;
use crate::settings::group;

/// Where new keys are pressed.
const RECORD: &str = "keys-record";
/// Around a condition that is put together.
const PADDING: f32 = 17.0;
/// What is written as code in a small button.
const SMALL_CODE: TextStyle = TextStyle::new(11.0, 500.0).mono().lh(16.5);

/// What is going on at this page.
#[derive(Default)]
pub struct Binding {
    search: TextEdit,
    draft: Option<Draft>,
    menus: HashMap<String, MenuState>,
    commands: ComboboxState,
    pub(super) picks: HashMap<String, SelectState>,
}

/// A rule while it is changed or made.
pub(super) struct Draft {
    /// The one it takes the place of.
    from: Option<Rule>,
    of: Option<Shortcut>,
    keys: Option<Chord>,
    /// The next keys are taken.
    waiting: bool,
    /// When it works, as it is written.
    pub words: TextEdit,
    /// The same as it was last understood.
    pub kept: Option<When>,
    /// Whether the condition is being put together.
    open: bool,
}

impl Draft {
    fn new(from: Option<&Rule>) -> Self {
        let when = from.and_then(|it| it.when.clone());
        Self {
            from: from.cloned(),
            of: from.map(|it| it.of),
            keys: from.map(|it| it.keys),
            waiting: false,
            words: TextEdit::new(written(when.as_ref())),
            kept: when,
            open: false,
        }
    }

    pub fn when(&self) -> Result<Option<When>, Unreadable> {
        if self.words.text.trim().is_empty() { Ok(None) } else { self.words.text.parse().map(Some) }
    }

    pub fn set_when(&mut self, when: Option<When>) {
        self.words = TextEdit::new(written(when.as_ref()));
        self.kept = when;
    }

    fn rule(&self) -> Option<Rule> {
        Some(Rule { of: self.of?, keys: self.keys?, when: self.when().ok()? })
    }

    /// Whether there is something to save.
    fn is_changed(&self) -> bool {
        self.from.is_none() || self.rule() != self.from
    }
}

fn written(when: Option<&When>) -> String {
    when.map(ToString::to_string).unwrap_or_default()
}

#[cfg(debug_assertions)]
impl Binding {
    /// A condition being put together, for a picture.
    pub fn with_condition() -> Self {
        let rule = Shortcuts::default().all().find(|it| it.of == Shortcut::Palette).cloned();
        let mut draft = Draft::new(rule.as_ref());
        draft.set_when("!terminalFocus && (previewFocus || !previewOpen)".parse().ok());
        draft.open = true;
        Self { draft: Some(draft), ..Self::default() }
    }

    /// A rule being made that is not alone with its keys, for a picture.
    pub fn with_new() -> Self {
        let mut draft = Draft::new(None);
        draft.of = Some(Shortcut::NewThread);
        draft.keys = "mod+b".parse().ok();
        Self { draft: Some(draft), ..Self::default() }
    }
}

impl Binding {
    pub fn is_waiting(&self) -> bool {
        self.draft.as_ref().is_some_and(|it| it.waiting)
    }

    pub(super) fn draft(&mut self) -> Option<&mut Draft> {
        self.draft.as_mut()
    }

    /// Forgets about a rule that stays as it is.
    fn tidy(&mut self) {
        self.draft.take_if(|it| !it.waiting && !it.open && !it.is_changed());
    }

    fn edits(&self, rule: &Rule) -> Option<&Draft> {
        self.draft.as_ref().filter(|it| it.from.as_ref() == Some(rule))
    }
}

impl App {
    fn change_rule(&mut self, rule: &Rule) -> &mut Draft {
        if self.binding.edits(rule).is_none() {
            self.binding.draft = None;
            self.binding.picks.clear();
        }
        self.binding.draft.get_or_insert_with(|| Draft::new(Some(rule)))
    }

    fn record(&mut self, rule: &Rule, tx: &mut Tx) {
        self.change_rule(rule).waiting = true;
        tx.focus_when_shown(RECORD, false);
    }

    /// Takes every key while some are waited for.
    fn record_key(&mut self, back: &str, key: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(draft) = &mut self.binding.draft else { return false };
        let alone = !(key.mods.cmd || key.mods.ctrl || key.mods.alt || key.mods.shift || key.mods.logo);
        if key.key == Key::Tab && !draft.waiting {
            return false;
        }
        if key.key == Key::Escape && alone {
            if draft.from.is_some() {
                self.binding.draft = None;
                tx.focus_when_shown(back.to_owned(), false);
            } else {
                (draft.keys, draft.waiting) = (None, false);
            }
            return true;
        }
        let Some(keys) = pressed(key, tx) else { return true };
        (draft.keys, draft.waiting) = (Some(keys), false);
        // With keys, one that had none works again as it usually does.
        if let Some(from) = draft.from.as_ref().filter(|it| it.is_off() && draft.words.text == "false") {
            let usual = self.shortcuts.usual(from).and_then(|it| it.when.clone());
            draft.set_when(usual);
        }
        true
    }

    fn save_rule(&mut self) {
        let Some(draft) = &self.binding.draft else { return };
        if let Some(rule) = draft.rule() {
            self.shortcuts.put(rule, draft.from.as_ref());
            self.binding.draft = None;
        }
    }

    fn close_condition(&mut self) {
        if let Some(draft) = &mut self.binding.draft {
            draft.open = false;
            if draft.when().is_err() {
                let kept = draft.kept.clone();
                draft.set_when(kept);
            }
        }
        self.binding.picks.clear();
        self.binding.tidy();
    }

    /// A rule of the shortcuts in place of this one.
    fn replace_rule(&mut self, rule: &Rule, with: Rule) {
        self.shortcuts.put(with, Some(rule));
        self.binding.draft = None;
    }
}

/// The line of a command, or the first one if several keys do it.
pub fn key_of(shortcut: Shortcut) -> String {
    format!("{shortcut:?}")
}

pub fn page(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let mut all: Vec<&Rule> = app.shortcuts.all().collect();
    all.sort_by_key(|it| it.of.id());
    let search = app.binding.search.text.trim().to_lowercase();
    let mut parts = vec![group(look, "all", Some(texts.shortcuts), vec![head(app, look, room)])];
    let adds = app.binding.draft.as_ref().filter(|it| it.from.is_none());
    parts.extend(adds.map(|it| group(look, "new", None, vec![new_line(app, it, look, layer)])));
    let mut any = false;
    for area in Area::ALL {
        let mut rows = Vec::new();
        let mut before = None;
        let mut nth = 0;
        for rule in all.iter().filter(|it| it.of.area() == area) {
            nth = if before == Some(rule.of) { nth + 1 } else { 0 };
            before = Some(rule.of);
            if fits(rule, &search, texts) {
                let key = if nth == 0 { key_of(rule.of) } else { format!("{}-{nth}", key_of(rule.of)) };
                rows.push(line(app, rule, &key, look, layer));
            }
        }
        if !rows.is_empty() {
            any = true;
            parts.push(group(look, &format!("area-{area:?}"), Some(area.name(texts)), rows));
        }
    }
    if !any {
        let words = text(texts.keys_nothing).font(font::UI).color(look.theme.t.muted_foreground);
        let words = row().key("nothing").w_full().px(16.0).py(48.0).justify_center().child(words);
        parts.push(group(look, "none", None, vec![words]));
    }
    parts
}

fn fits(rule: &Rule, search: &str, texts: &Texts) -> bool {
    let has = |it: &str| it.to_lowercase().contains(search);
    search.is_empty()
        || has(rule.of.id())
        || has(&rule.of.name(texts))
        || has(&rule.keys.to_string())
        || has(&super::caps_of(rule.keys, texts).join("+"))
        || has(&written(rule.when.as_ref()))
        || (!Shortcuts::is_usual(rule) && has(texts.keys_custom))
}

/// The search and what makes a new rule.
fn head(app: &App, look: &Look, room: f32) -> El {
    let (theme, t, texts) = (&look.theme, &look.theme.t, look.texts);
    let field = TextInput::new(&app.binding.search)
        .plain()
        .text_style(font::UI)
        .label(texts.keys_search)
        .placeholder(texts.keys_search)
        .width(None)
        .on_edit(|app: &mut App| &mut app.binding.search)
        .on_key_preview(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            let clears = key.key == Key::Escape && !app.binding.search.text.is_empty();
            if clears {
                app.binding.search = TextEdit::new("");
            }
            clears
        })
        .build(&theme.kit)
        .key("keys-search");
    let field = well(look)
        .key("search")
        .h(34.0)
        .pl(10.0)
        .focus_within_ring(3.0, 0.0, t.ring.alpha(t.ring.a * 0.24))
        .child(icon(&icons::SEARCH, 14.0).color(t.foreground.alpha(t.foreground.a * 0.8)).a11y_hidden())
        .child(row().key("text").grow(1.0).min_w(0.0).ml(-7.0).child(field));
    // Without room for all three, the search has a line of its own.
    let narrow = room < 480.0;
    let field = if narrow { field.w_full() } else { field.w(0.0).grow(1.0) };
    let adds = app.binding.draft.as_ref().is_some_and(|it| it.from.is_none());
    let add = Button::new(texts.keys_add)
        .kind(Kind::Outline)
        .glyph(&icons::PLUS)
        .enabled(!adds)
        .build(look, |app: &mut App| {
            app.binding.picks.clear();
            app.binding.draft = Some(Draft::new(None));
        })
        .key("add");
    let file = Button::sign(&icons::FILE_BRACES, texts.keys_file)
        .kind(Kind::Outline)
        .size(Size::Usual)
        .enabled(app.has_shortcuts_file())
        .build(look, App::open_shortcuts_file)
        .key("file");
    row()
        .key("head")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .child(field)
        .child(add)
        .child(file)
}

/// `name` and what stands below it, with room for the keys.
fn frame(name: El, below: El, keys: El) -> El {
    let about = col().key("about").grow(1.0).min_w(160.0).gap(4.0).child(name).child(below);
    row()
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(12.0)
        .center_y()
        .justify_between()
        .flex_wrap()
        .hover_group()
        .child(about)
        .child(keys)
}

fn line(app: &App, rule: &Rule, key: &str, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let draft = app.binding.edits(rule);
    let changed = draft.is_some_and(Draft::is_changed);
    let name = rule.of.name(texts);
    let own = (!Shortcuts::is_usual(rule)).then(|| badge(look, Tone::Outline, texts.keys_custom, true));
    let title = row()
        .key("title")
        .w_full()
        .min_h(20.0)
        .gap(8.0)
        .center_y()
        .child(text(name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground).wrap().shrink())
        .children(own);
    let below = if rule.is_off() && !changed {
        row().key("when").w_full().min_h(24.0).center_y().child(
            text(texts.keys_unassigned_why).font(font::SMALL).color(t.muted_foreground).wrap().shrink(),
        )
    } else {
        let from = rule.clone();
        when(app, look, key, draft, rule.when.as_ref(), layer, move |app: &mut App| {
            app.change_rule(&from).open = true;
        })
    };
    let now = draft.map_or_else(|| Some(rule.clone()), Draft::rule);
    let conflicts = now.map(|it| app.shortcuts.conflicts(&it, Some(rule))).unwrap_or_default();
    let shown = draft.is_some_and(|it| it.waiting || changed);
    let keys = row()
        .key("keys")
        .gap(6.0)
        .center_y()
        .children(warning(look, &conflicts))
        .child(menu(app, rule, key, look, layer))
        .children(draft.filter(|_| changed).map(|it| save(look, it)))
        .child(match draft.filter(|_| shown) {
            Some(it) => record(look, it, &name, pill_key(key)),
            None => pill(look, rule, &name, key),
        });
    frame(title, below, keys).key(key.to_owned())
}

fn pill_key(key: &str) -> String {
    format!("keys-{key}")
}

/// The keys of a rule. A press asks for others.
fn pill(look: &Look, rule: &Rule, name: &str, key: &str) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let caps = super::caps_of(rule.keys, texts);
    let (said, face) = if rule.is_off() {
        let words = text(texts.keys_unassigned).font(font::UI).color(t.muted_foreground);
        (texts.keys_unassigned.to_owned(), words)
    } else {
        (caps.join("+"), keycaps(look, &caps).key("caps"))
    };
    let from = rule.clone();
    row()
        .key(pill_key(key))
        .h(28.0)
        .px(6.0)
        .mr(-6.0)
        .center_y()
        .radius(6.0)
        .border(1.0, Color::TRANSPARENT)
        .hover_border(t.border.alpha(t.border.a * 0.7))
        .hover_fill(t.accent)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{name}: {said}"))
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(face)
        .on_press(move |app: &mut App, tx: &mut Tx| app.record(&from, tx))
}

/// Where the new keys are pressed. `back` is what has the keyboard after Escape.
fn record(look: &Look, draft: &Draft, name: &str, back: String) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let keys = draft.keys.filter(|_| !draft.waiting).map(|it| it.to_string());
    let hint = if draft.waiting { texts.keys_press } else { texts.keys_unassigned };
    let words = match &keys {
        Some(it) => text(it.clone()).color(t.foreground),
        None => text(hint).color(t.muted_foreground.alpha(t.muted_foreground.a * 0.72)),
    };
    let ring = if draft.waiting { t.ring } else { t.input };
    well(look)
        .key(RECORD)
        .w(176.0)
        .h(28.0)
        .px(10.0)
        .border(1.0, ring)
        .cursor(Cursor::Text)
        .role("button")
        .label(format!("{name}: {}", keys.as_deref().unwrap_or(hint)))
        .focusable(true)
        .focus_ring(3.0, 0.0, t.ring.alpha(t.ring.a * 0.24))
        .child(words.key("words").font(font::CODE).truncate().shrink())
        .on_press(|app: &mut App| {
            if let Some(draft) = app.binding.draft() {
                draft.waiting = true;
            }
        })
        .on_key_preview(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| app.record_key(&back, key, tx))
        .on_focus_change(|app: &mut App, focused, _| {
            if let Some(draft) = app.binding.draft() {
                draft.waiting = focused;
            }
            if !focused {
                app.binding.tidy();
            }
        })
}

fn save(look: &Look, draft: &Draft) -> El {
    Button::new(look.texts.save)
        .kind(Kind::Main)
        .size(Size::Sm)
        .enabled(draft.rule().is_some())
        .build(look, App::save_rule)
        .key("save")
}

fn warning(look: &Look, conflicts: &[Shortcut]) -> Option<El> {
    let texts = look.texts;
    if conflicts.is_empty() {
        return None;
    }
    let mut names: Vec<_> = conflicts.iter().take(3).map(|it| it.name(texts)).collect();
    if conflicts.len() > names.len() {
        names.push("…".into());
    }
    let said = format!("{} {}.", texts.keys_conflict, names.join(", "));
    Some(alert(look, &said, texts.keys_conflict_why).key("conflict"))
}

/// A sign that says what is the matter to whoever points at it.
pub(super) fn alert(look: &Look, said: &str, more: &str) -> El {
    let t = &look.theme.t;
    row()
        .size(size::TARGET, size::TARGET)
        .mx(-2.0)
        .center()
        .radius(size::SMALL_RADIUS)
        .hover_fill(t.warning.alpha(0.1))
        .focusable(true)
        .role("img")
        .label(said.to_owned())
        .help(format!("{said} {more}"))
        .child(icon(&icons::TRIANGLE_ALERT, 14.0).color(t.warning).a11y_hidden())
}

/// What else can be done with a rule. It is seen once the pointer is on the line.
fn menu(app: &App, rule: &Rule, key: &str, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let state = app.binding.menus.get(key).cloned().unwrap_or_default();
    let of = key.to_owned();
    let face = Button::sign(&icons::ELLIPSIS, texts.keys_actions)
        .kind(Kind::GhostMuted)
        .size(Size::Sm)
        .on(state.is_open())
        .face(look);
    let menu = Menu::new(format!("keys-menu-{key}"))
        .label(texts.keys_actions)
        .trigger(face)
        .placement(Placement::BottomEnd)
        .open_state(&state, move |app: &mut App| app.binding.menus.entry(of.clone()).or_default());
    let usual = Shortcuts::is_usual(rule);
    let back = app.shortcuts.usual(rule).filter(|_| !usual);
    let item = |name: &str, key: &str| MenuItem::new(name.to_owned()).key(key.to_owned());
    let menu = match back {
        Some(back) => {
            let from = rule.clone();
            menu.item(
                item(texts.keys_reset, "reset")
                    .on_select(move |app: &mut App| app.replace_rule(&from, back.clone())),
            )
        }
        None => menu,
    };
    let from = rule.clone();
    let menu = if usual {
        menu.item(
            item(texts.keys_unassign, "unassign")
                .danger(true)
                .on_select(move |app: &mut App| app.replace_rule(&from, from.off())),
        )
    } else if !rule.is_off() {
        menu.item(item(texts.remove, "remove").danger(true).on_select(move |app: &mut App| {
            app.shortcuts.remove(&from);
            app.binding.draft = None;
        }))
    } else {
        menu
    };
    let menu = menu.build(&look.theme.kit, layer);
    let place = row().key("more").child(menu);
    if state.is_open() { place } else { place.group_opacity(0.0, 1.0) }
}

/// When a rule works, with a way to change it.
fn when(
    app: &App,
    look: &Look,
    key: &str,
    draft: Option<&Draft>,
    now: Option<&When>,
    layer: &mut Vec<El>,
    open: impl Fn(&mut App) + 'static,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let said = draft.map_or_else(|| written(now), |it| it.words.text.trim().to_owned());
    let ink = if said.is_empty() { t.muted_foreground } else { t.foreground };
    let shown = if said.is_empty() { texts.keys_always.to_owned() } else { said };
    let is_open = draft.is_some_and(|it| it.open);
    let face = row()
        .key("face")
        .h(20.0)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .min_w(0.0)
        .shrink()
        .radius(size::SMALL_RADIUS)
        .group_fill(t.accent)
        .child(text(shown.clone()).key("words").font(SMALL_CODE).color(ink).truncate().shrink())
        .child(
            icon(&icons::CHEVRON_DOWN, 14.0)
                .color(t.muted_foreground.alpha(t.muted_foreground.a * 0.6))
                .a11y_hidden(),
        );
    // Higher than it looks, so that it is easy to hit.
    let trigger = row()
        .h(size::TARGET)
        .min_w(0.0)
        .shrink()
        .center_y()
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {shown}", texts.keys_edit_when))
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(face)
        .on_press(move |app: &mut App| if is_open { app.close_condition() } else { open(app) });
    let mut lists = Vec::new();
    let mut popover = Popover::new(format!("keys-when-{key}"))
        .trigger(trigger)
        .label(texts.keys_edit_when)
        .open(is_open)
        .placement(Placement::BottomStart)
        .boundary(crate::view::BELOW_BAR)
        .padding(PADDING)
        .width(condition::WIDE + 2.0 * PADDING)
        .close_on_escape(true)
        .on_close(App::close_condition);
    if let Some(draft) = draft.filter(|_| is_open) {
        popover = popover.child(condition::editor(app, draft, look, &mut lists));
    }
    let popover = popover.build(&look.theme.kit, layer);
    // The lists that open in it lie above it.
    layer.append(&mut lists);
    row()
        .key("when")
        .w_full()
        .min_h(24.0)
        .gap(6.0)
        .center_y()
        .child(
            text(texts.keys_when)
                .key("word")
                .font(font::SMALL)
                .color(t.muted_foreground.alpha(t.muted_foreground.a * 0.7)),
        )
        .child(row().key("place").min_w(0.0).shrink().child(popover.min_w(0.0).shrink()))
}

/// The line on which a further rule is made.
fn new_line(app: &App, draft: &Draft, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let title = text(texts.keys_new).key("title").font(font::UI_MEDIUM).color(t.foreground);
    let below = when(app, look, "new", Some(draft), None, layer, |app: &mut App| {
        if let Some(draft) = app.binding.draft() {
            draft.open = true;
        }
    });
    let conflicts = draft.rule().map(|it| app.shortcuts.conflicts(&it, None)).unwrap_or_default();
    let name = draft.of.map_or_else(|| texts.keys_command.to_owned(), |it| it.name(texts));
    let mut commands: Vec<_> = Shortcut::ALL.into_iter().map(|it| (it.name(texts), it)).collect();
    commands.sort();
    let options: Vec<_> = commands
        .into_iter()
        .map(|(name, it)| {
            let keys = app.shortcuts.said(it, texts).unwrap_or_default();
            ComboboxOption::new(it.id(), name).detail(keys)
        })
        .collect();
    let chosen = draft.of.map(Shortcut::id);
    let trigger = crucible_kit::field(look, &name, 224.0, app.binding.commands.is_open())
        .role("button")
        .label(format!("{}: {name}", texts.keys_command))
        .focusable(true);
    let command = Combobox::new("keys-command", &app.binding.commands, &options, |app: &mut App| {
        &mut app.binding.commands
    })
    .label(texts.keys_command)
    .current(chosen)
    .search_placeholder(texts.search)
    .empty_message(texts.nothing_found)
    .width(384.0)
    .trigger(trigger)
    .on_choose(|app: &mut App, id, _| {
        if let Some(draft) = app.binding.draft() {
            draft.of = Shortcut::of(id);
        }
    })
    .build(&look.theme.kit, layer);
    let cancel = Button::sign(&icons::X, texts.cancel)
        .kind(Kind::GhostMuted)
        .size(Size::Sm)
        .build(look, |app: &mut App| app.binding.draft = None)
        .key("cancel");
    let keys = row()
        .key("keys")
        .min_w(0.0)
        .shrink()
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .child(command)
        .children(warning(look, &conflicts))
        .child(record(look, draft, texts.keys_new, RECORD.to_owned()))
        .child(save(look, draft))
        .child(cancel);
    frame(title, below, keys).key("line").fill(t.muted.alpha(t.muted.a * 0.15))
}
