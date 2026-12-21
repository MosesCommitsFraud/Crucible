//! Puts together when a shortcut works: as words, or from conditions and groups of them.

use crucible_kit::{Button, Kind, Look, Size, ToggleKind, field, toggle, well};
use crucible_theme::{font, icons, size};
use rune::{El, ScrollSpec, TextEdit, col, el, icon, row, text};
use rune_kit::{Select, SelectOption, SelectState, TextInput, headless};

use super::page::{Draft, alert};
use super::when::{KNOWN, When};
use crate::app::App;

pub const WIDE: f32 = 544.0;
/// How far a part of a group stands to the right, with the line that belongs to the group.
const STEP: f32 = 16.0;

fn first() -> When {
    When::is(KNOWN[0])
}

/// A group to begin with, which says two different things.
fn beginning(every: bool) -> Option<When> {
    When::of(vec![first(), first().not()], every)
}

impl App {
    fn condition_words(&mut self) -> &mut TextEdit {
        match self.binding.draft() {
            Some(it) => &mut it.words,
            None => &mut self.list.search,
        }
    }

    /// Another part at `path` of the condition that is being changed, or none.
    fn put_part(&mut self, path: &[usize], part: Option<When>) {
        let Some(draft) = self.binding.draft() else { return };
        let Ok(when) = draft.when() else { return };
        draft.set_when(match when {
            Some(it) => it.with(path, part),
            None => part,
        });
        self.binding.picks.clear();
    }

    /// Something that has to hold as well.
    fn add_part(&mut self, part: Option<When>) {
        let Some(draft) = self.binding.draft() else { return };
        let Ok(when) = draft.when() else { return };
        draft.set_when(When::of(when.into_iter().chain(part).collect(), true));
    }
}

pub fn editor(app: &App, draft: &Draft, look: &Look, lists: &mut Vec<El>) -> El {
    let (theme, t, texts) = (&look.theme, &look.theme.t, look.texts);
    let when = draft.when();
    let add = |main: bool, words: &'static str, key: &str, part: fn() -> Option<When>| {
        Button::new(words)
            .kind(if main { Kind::Main } else { Kind::Outline })
            .size(Size::Compact)
            .glyph(&icons::PLUS)
            .enabled(when.is_ok())
            .build(look, move |app: &mut App| app.add_part(part()))
            .key(key.to_owned())
    };
    let both = |main: bool| {
        [
            add(main, texts.keys_condition, "condition", || Some(first())),
            add(false, texts.keys_group, "group", || beginning(false)),
        ]
    };
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(texts.keys_when).key("title").font(font::UI_MEDIUM).color(t.foreground).grow(1.0))
        .children(both(false));
    let written = TextInput::new(&draft.words)
        .label(texts.keys_expression)
        .placeholder(texts.keys_always)
        .plain()
        .width(None)
        .text_style(font::CODE)
        .on_edit(App::condition_words)
        .build(&theme.kit)
        .key("words");
    let unknown = when.iter().flatten().flat_map(When::unknown).collect::<Vec<_>>().join(", ");
    let unknown = (!unknown.is_empty()).then(|| {
        let said = format!("{}: {unknown}.", texts.keys_unknown);
        alert(look, &said, texts.keys_unknown_why).key("unknown")
    });
    let words = row()
        .key("line")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            well(look)
                .key("field")
                .w(0.0)
                .h(30.0)
                .grow(1.0)
                .focus_within_ring(3.0, 0.0, t.ring.alpha(t.ring.a * 0.24))
                .child(row().key("text").grow(1.0).min_w(0.0).child(written)),
        )
        .children(unknown);
    let wrong = when.is_err().then(|| {
        row()
            .key("wrong")
            .w_full()
            .gap(6.0)
            .center_y()
            .child(icon(&icons::CIRCLE_X, 14.0).color(t.destructive_foreground).a11y_hidden())
            .child(
                text(texts.keys_wrong_expression)
                    .font(font::TINY)
                    .color(t.destructive_foreground)
                    .wrap()
                    .shrink()
                    .live_region(rune::LiveRegion::Polite),
            )
    });
    let parts = match &when {
        Err(_) => col()
            .key("parts")
            .w_full()
            .padding(16.0)
            .center()
            .radius(size::CONTROL_RADIUS)
            .border(1.0, t.destructive.alpha(0.3))
            .child(text(texts.keys_fix).font(font::SMALL).color(t.destructive_foreground).wrap()),
        Ok(None) => row()
            .key("parts")
            .w_full()
            .padding(12.0)
            .gap(8.0)
            .radius(6.0)
            .fill(t.muted.alpha(t.muted.a * 0.15))
            .border(1.0, t.border.alpha(t.border.a * 0.8))
            .children(both(true)),
        Ok(Some(it)) => {
            Tree { app, look, lists }.part(it, Vec::new(), WIDE, Some(texts.keys_clear_when)).key("parts")
        }
    };
    col()
        .key("condition")
        .w(WIDE)
        .min_h(0.0)
        .shrink()
        .gap(12.0)
        .child(head)
        .child(col().key("written").w_full().gap(6.0).child(words).children(wrong))
        .child(col().key("scroll").w_full().min_h(0.0).shrink().scroll(ScrollSpec::default()).child(parts))
}

struct Tree<'a, 'b> {
    app: &'a App,
    look: &'a Look,
    lists: &'b mut Vec<El>,
}

impl Tree<'_, '_> {
    /// One condition or a group, `wide` as it may be. `remove` is what the button says that takes it out.
    fn part(&mut self, when: &When, path: Vec<usize>, wide: f32, remove: Option<&str>) -> El {
        let t = &self.look.theme.t;
        let deep = !path.is_empty();
        let (inner, denied) = match when {
            When::Not(it) => (&**it, true),
            it => (it, false),
        };
        if let When::Is(name) = inner {
            let list = wide - 20.0 - 48.0 - if remove.is_some() { 36.0 } else { 0.0 };
            return row()
                .w(wide)
                .padding(9.0)
                .gap(8.0)
                .center_y()
                .radius(6.0)
                .fill(t.background.alpha(0.6))
                .border(1.0, t.border.alpha(t.border.a * 0.7))
                .child(self.not(inner, denied, &path))
                .child(self.names(name, denied, &path, list))
                .children(remove.map(|it| self.remove(it, &path)));
        }
        let ground = if deep { t.background.alpha(0.55) } else { t.muted.alpha(t.muted.a * 0.1) };
        let group = col()
            .w(wide)
            .padding(9.0)
            .gap(8.0)
            .radius(size::CONTROL_RADIUS)
            .fill(ground)
            .border(1.0, t.border.alpha(t.border.a * if deep { 0.7 } else { 0.6 }));
        let room = wide - 18.0;
        let head = row().key("head").w_full().gap(8.0).center_y();
        if denied {
            let mut within = path.clone();
            within.push(0);
            let head = head
                .child(self.not(inner, true, &path))
                .child(rune::spacer())
                .children(remove.map(|it| self.remove(it, &path)));
            let inside = self.part(inner, within, room - STEP, None);
            return group.child(head).child(self.step(0, inside));
        }
        let (parts, every) = match inner {
            When::All(all) => (all, true),
            When::Any(all) => (all, false),
            When::Is(_) | When::Not(_) => return group,
        };
        let head = head
            .child(self.kind(parts, every, &path))
            .child(self.more(when, every, false, &path))
            .child(self.more(when, every, true, &path))
            .child(rune::spacer())
            .children(remove.map(|it| self.remove(it, &path)));
        let texts = self.look.texts;
        let rows: Vec<_> = parts
            .iter()
            .enumerate()
            .map(|(at, it)| {
                let mut within = path.clone();
                within.push(at);
                let alone = match it {
                    When::Is(_) => true,
                    When::Not(it) => matches!(**it, When::Is(_)),
                    _ => false,
                };
                let said = if alone { texts.keys_remove_condition } else { texts.keys_remove_group };
                let part = self.part(it, within, room - STEP, Some(said));
                self.step(at, part)
            })
            .collect();
        group.child(head).children(rows)
    }

    /// A part of a group with the line that leads to it.
    fn step(&self, at: usize, part: El) -> El {
        let line = self.look.theme.t.border;
        let down = el().absolute(6.0, 0.0).w(1.0).h_full().fill(line).a11y_hidden();
        let over = el().absolute(6.0, 16.0).w(10.0).h(1.0).fill(line).a11y_hidden();
        row().key(format!("part-{at}")).w_full().pl(STEP).child(down).child(over).child(part.key("part"))
    }

    fn not(&self, inner: &When, denied: bool, path: &[usize]) -> El {
        let texts = self.look.texts;
        let said = format!("{} {inner}", texts.keys_not);
        let other = if denied { inner.clone() } else { inner.clone().not() };
        let path = path.to_vec();
        toggle(
            self.look,
            ToggleKind::Outline,
            Some(texts.keys_not),
            None,
            &said,
            denied,
            move |app: &mut App| app.put_part(&path, Some(other.clone())),
        )
        .h(28.0)
        .min_w(40.0)
        .radius(6.0)
        .key("not")
    }

    fn remove(&self, said: &str, path: &[usize]) -> El {
        let path = path.to_vec();
        Button::sign(&icons::MINUS, said)
            .kind(Kind::Ghost)
            .size(Size::Sm)
            .build(self.look, move |app: &mut App| app.put_part(&path, None))
            .key("remove")
    }

    /// Adds a condition or a group to a group.
    fn more(&self, when: &When, every: bool, group: bool, path: &[usize]) -> El {
        let texts = self.look.texts;
        let (words, key, part) = if group {
            (texts.keys_group, "group", beginning(!every))
        } else {
            (texts.keys_condition, "condition", Some(first()))
        };
        let with = When::of(std::iter::once(when.clone()).chain(part).collect(), every);
        let path = path.to_vec();
        Button::new(words)
            .kind(Kind::Outline)
            .size(Size::Compact)
            .glyph(&icons::PLUS)
            .build(self.look, move |app: &mut App| app.put_part(&path, with.clone()))
            .key(key)
    }

    /// Whether all parts have to hold or any.
    fn kind(&mut self, parts: &[When], every: bool, path: &[usize]) -> El {
        let texts = self.look.texts;
        let (parts, path) = (parts.to_vec(), path.to_vec());
        let options = vec![SelectOption::new("and", texts.keys_and), SelectOption::new("or", texts.keys_or)];
        let current = if every { "and" } else { "or" };
        self.list("kind", &path.clone(), options, current, 144.0, move |app, id| {
            app.put_part(&path, When::of(parts.clone(), id == "and"));
        })
    }

    fn names(&mut self, name: &str, denied: bool, path: &[usize], wide: f32) -> El {
        let own = (!KNOWN.contains(&name)).then_some(name);
        let options = own.into_iter().chain(KNOWN).map(|it| SelectOption::new(it, it)).collect();
        let path = path.to_vec();
        self.list("name", &path.clone(), options, name, wide, move |app, id| {
            let when = When::is(id);
            app.put_part(&path, Some(if denied { when.not() } else { when }));
        })
    }

    fn list(
        &mut self,
        kind: &str,
        path: &[usize],
        options: Vec<SelectOption>,
        current: &str,
        wide: f32,
        choose: impl Fn(&mut App, &str) + Clone + 'static,
    ) -> El {
        let texts = self.look.texts;
        let steps: String = path.iter().map(|it| format!("-{it}")).collect();
        let key = format!("keys-{kind}{steps}");
        let state: SelectState = self.app.binding.picks.get(&key).copied().unwrap_or_default();
        let shown = options.iter().find(|it| it.id() == current).map_or(current, |it| it.label());
        let face = field(self.look, shown, wide, state.is_open()).radius(6.0);
        let of = key.clone();
        let trigger = headless::Select::new(key.clone())
            .options(options.clone())
            .label(texts.keys_condition)
            .current(Some(current))
            .open_state(&state, move |app: &mut App| app.binding.picks.entry(of.clone()).or_default())
            .trigger(face)
            .build_trigger();
        let of = key.clone();
        Select::options(key, options)
            .label(texts.keys_condition)
            .current(Some(current))
            .open_state(&state, move |app: &mut App| app.binding.picks.entry(of.clone()).or_default())
            .on_choose(move |app: &mut App, id, _| choose(app, id))
            .build_overlay(&self.look.theme.kit, self.lists);
        trigger
    }
}
