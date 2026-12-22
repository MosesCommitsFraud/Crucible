//! What the pages of the settings are put together from: titled groups of rows, each with a name, what it means and
//! something to set it with. Their measures are those of T3 Code, see THIRD_PARTY_NOTICES.md.

use std::borrow::Cow;

use crucible_kit::{Button, Kind, Look, Size, field_after};
use crucible_theme::{font, icons, size};
use rune::{Color, El, Shadow, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{ControlSize, SegmentedControl, Select, SelectOption, Switch, headless};

use crate::app::App;

/// The room the words of a line keep at most beside what is on it: short ones keep all of theirs, longer ones go on
/// in new lines.
const MIN_WORDS: f32 = 160.0;
/// Longer lines are hard to read.
const MAX_WORDS: f32 = 672.0;
/// How wide a field is that opens a list of choices.
pub(super) const FIELD: f32 = 176.0;

/// What choosing something does: the place of what was chosen among all there is.
type Choose = fn(&mut App, usize, &mut Tx);

/// The box that rows lie in.
pub fn panel(look: &Look) -> El {
    let t = &look.theme.t;
    col()
        .key("rows")
        .w_full()
        .padding(1.0)
        .radius(size::CARD_RADIUS)
        .clip_rounded(size::CARD_RADIUS)
        .fill(t.card.alpha(t.card.a * 0.4))
        .border(1.0, t.border.alpha(t.border.a * 0.6))
        .box_shadow(Shadow { y: 1.0, blur: 2.0, color: Color::BLACK.alpha(0.05), ..Shadow::default() })
}

/// Rows with a line between each two.
pub fn card(look: &Look, rows: Vec<El>) -> El {
    let t = &look.theme.t;
    let mut parts = Vec::with_capacity(rows.len() * 2);
    for it in rows {
        if !parts.is_empty() {
            let line = el().key(format!("line-{}", parts.len())).w_full().h(1.0);
            parts.push(line.fill(t.border.alpha(t.border.a * 0.5)).a11y_hidden());
        }
        parts.push(it);
    }
    panel(look).children(parts)
}

/// A group whose first line is more than a title.
pub fn headed(key: &str, head: El, rows: El) -> El {
    col().key(key.to_owned()).w_full().pb(32.0).gap(10.0).child(head).child(rows)
}

/// Rows that belong together, below what they are about.
pub fn group(look: &Look, key: &str, title: Option<&str>, rows: Vec<El>) -> El {
    let title = title.map(|it| {
        let words =
            text(it.to_owned()).key("title").font(font::SECTION).color(look.theme.t.foreground).wrap();
        row().key("head").w_full().min_h(28.0).px(16.0).center_y().child(words)
    });
    let rows = card(look, rows);
    match title {
        Some(title) => headed(key, title, rows),
        None => col().key(key.to_owned()).w_full().pb(32.0).child(rows),
    }
}

/// A button that puts back what was changed. It stands behind the name of what it is about.
pub(super) fn put_back(look: &Look, back: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    Button::sign(&icons::ARROW_BACK_UP, look.texts.reset)
        .kind(Kind::GhostMuted)
        .size(Size::Micro)
        .build(look, back)
        .key("reset")
}

/// Something with a few choices: a switch where they are off and on, else all of them in one row.
pub fn setting(
    look: &Look,
    key: &str,
    name: &str,
    detail: Option<&str>,
    choices: &[&str],
    (chosen, usual): (Option<usize>, Option<usize>),
    choose: Choose,
) -> El {
    let reset = usual
        .filter(|it| chosen.is_some_and(|chosen| chosen != *it))
        .map(|usual| put_back(look, move |app, tx| choose(app, usual, tx)));
    // Nobody reads two words to see whether something is on.
    if *choices == [look.texts.off, look.texts.on] {
        let switch = switch(look, name, chosen == Some(1), choose);
        return line_with(look, name, detail, reset).key(key.to_owned()).child(switch);
    }
    let control = SegmentedControl::new(choices, chosen)
        .key("choice")
        .label(name)
        .fit()
        .look(look.theme.segmented())
        .on_pick(choose)
        .build(&look.theme.kit);
    line_with(look, name, detail, reset).key(key.to_owned()).child(held(look, control))
}

/// It is put on with 1 and off with 0.
pub(super) fn switch(
    look: &Look,
    name: &str,
    on: bool,
    choose: impl Fn(&mut App, usize, &mut Tx) + 'static,
) -> El {
    let switch = Switch::new(on)
        .key("choice")
        .label(name)
        .hide_label()
        .control_size(ControlSize::Regular)
        .on_toggle_tx(move |app: &mut App, tx: &mut Tx| choose(app, usize::from(!on), tx))
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y();
    held(look, switch)
}

/// Something with choices that open as a list below a field. `key` has to be the only one of its kind in the window.
pub fn pick(
    app: &App,
    look: &Look,
    layer: &mut Vec<El>,
    key: &'static str,
    (name, detail): (&str, Option<&str>),
    (choices, chosen, usual): (&[&str], Option<usize>, usize),
    choose: Choose,
) -> El {
    Pick { key, name, detail, choices, chosen, usual, wide: FIELD, picture: None }
        .build(app, look, layer, choose)
}

/// What [`pick`] shows, for one that looks a little different.
pub struct Pick<'a> {
    pub key: &'static str,
    pub name: &'a str,
    pub detail: Option<&'a str>,
    pub choices: &'a [&'a str],
    pub chosen: Option<usize>,
    pub usual: usize,
    /// How wide the field is at least.
    pub wide: f32,
    /// Shows what is chosen, in front of its name.
    pub picture: Option<El>,
}

impl Pick<'_> {
    pub fn build(self, app: &App, look: &Look, layer: &mut Vec<El>, choose: Choose) -> El {
        let Self { key, name, detail, usual, .. } = self;
        let reset = self
            .chosen
            .filter(|it| *it != usual)
            .map(|_| put_back(look, move |app, tx| choose(app, usual, tx)));
        let field = self.field(app, look, layer, choose);
        line_with(look, name, detail, reset).key(key).child(held(look, field))
    }

    /// Without its line, for one that has more than this.
    pub fn field(
        self,
        app: &App,
        look: &Look,
        layer: &mut Vec<El>,
        choose: impl Fn(&mut App, usize, &mut Tx) + Clone + 'static,
    ) -> El {
        let Self { key, name, choices, chosen, wide, picture, .. } = self;
        let list = List { key: key.into(), name, choices, chosen, wide, picture };
        list.build(app, look, layer, choose)
    }
}

/// A field that opens a list of choices. Where there is one for each of many things, `key` tells them apart.
pub struct List<'a> {
    pub key: Cow<'static, str>,
    pub name: &'a str,
    pub choices: &'a [&'a str],
    pub chosen: Option<usize>,
    pub wide: f32,
    pub picture: Option<El>,
}

impl List<'_> {
    pub fn build(
        self,
        app: &App,
        look: &Look,
        layer: &mut Vec<El>,
        choose: impl Fn(&mut App, usize, &mut Tx) + Clone + 'static,
    ) -> El {
        /// What is in a field besides the words, and how wide it gets at most.
        const BESIDE: f32 = 36.0;
        const WIDEST: f32 = 320.0;
        let Self { key, name, choices, chosen, wide, picture } = self;
        let options: Vec<_> =
            choices.iter().enumerate().map(|(at, it)| SelectOption::new(at.to_string(), *it)).collect();
        let current = chosen.map(|it| it.to_string());
        let state = app.picks.get(&key).copied().unwrap_or_default();
        let shown = chosen.and_then(|it| choices.get(it)).copied().unwrap_or_default();
        let words = rune::text::measure(shown, &[], font::UI, None).0.ceil();
        let wide = if picture.is_some() { wide } else { wide.max((words + BESIDE).min(WIDEST)) };
        let id = format!("{key}-choice");
        let twin = key.clone();
        // The kit's own field is smaller than ours, the list below it is not.
        let field = headless::Select::new(id.clone())
            .options(options.clone())
            .label(name)
            .current(current.as_deref())
            .open_state(&state, move |app: &mut App| app.picks.entry(twin.clone()).or_default())
            .trigger(field_after(look, picture, shown, wide, state.is_open()))
            .build_trigger();
        Select::options(id, options)
            .label(name)
            .current(current.as_deref())
            .open_state(&state, move |app: &mut App| app.picks.entry(key.clone()).or_default())
            .on_choose(move |app: &mut App, id, tx| {
                if let Ok(at) = id.parse() {
                    choose(app, at, tx);
                }
            })
            .build_overlay(&look.theme.kit, layer);
        field
    }
}

/// The same behind a picture.
pub fn led(picture: El, line: El) -> El {
    row().w_full().center_y().pl(16.0).child(picture).child(line.key("line").w(0.0).grow(1.0))
}

/// A control that can be used only where the settings can be changed.
pub(super) fn held(look: &Look, control: El) -> El {
    match look.fixed {
        Some(why) => row().key("fixed").help(why).child(row().opacity(0.5).inert().child(control)),
        None => control,
    }
}

/// A name with something about it below, and room for a control at the end.
pub fn line(look: &Look, name: &str, detail: Option<&str>) -> El {
    line_with(look, name, detail, None)
}

pub(super) fn line_with(look: &Look, name: &str, detail: Option<&str>, reset: Option<El>) -> El {
    line_noted(look, name, detail, None, reset)
}

/// With a `note` below what it means, about what is chosen at the moment.
pub(super) fn line_noted(
    look: &Look,
    name: &str,
    detail: Option<&str>,
    note: Option<&str>,
    reset: Option<El>,
) -> El {
    /// The lines of what something means stand a little closer than elsewhere.
    const DETAIL: TextStyle = TextStyle { line_height: 18.0, ..font::SMALL };
    /// What the control beside the words keeps away from them more than from words above it.
    const APART: f32 = 20.0;
    let t = &look.theme.t;
    let reset = reset.filter(|_| look.fixed.is_none());
    let detail = detail.map(|it| {
        text(it.to_owned()).key("detail").font(DETAIL).color(t.muted_foreground).wrap().wrap_anywhere()
    });
    let note = note
        .map(|it| text(it.to_owned()).key("note").font(font::SMALL).color(t.muted_foreground).wrap().pt(2.0));
    // The words keep room for themselves: where the control beside them does not fit as well, it goes below them.
    let words = rune::text::measure(name, &[], font::UI_MEDIUM, None).0.ceil();
    let named = text(name.to_owned()).key("name").font(font::UI_MEDIUM).color(t.foreground).wrap();
    let named = row().key("named").w_full().min_h(20.0).gap(6.0).center_y().child(named.shrink());
    let about = col()
        .key("about")
        .grow(1.0)
        .min_w(words.min(MIN_WORDS) + APART)
        .max_w(MAX_WORDS + APART)
        .pr(APART)
        .gap(4.0)
        .child(named.children(reset))
        .children(detail)
        .children(note);
    row().w_full().px(16.0).py(12.0).gap(12.0).center_y().justify_between().flex_wrap().child(about)
}

/// A choice between a few things: in one row where they fit in `room`, else as chips that wrap onto more rows, so
/// that no name is cut off.
pub fn choice(
    look: &Look,
    key: &str,
    label: &str,
    names: &[&str],
    at: usize,
    room: f32,
    pick: impl Fn(&mut App, usize) + Clone + 'static,
) -> El {
    let theme = &look.theme;
    let need: f32 = names
        .iter()
        .map(|it| rune::text::measure(it, &[], font::UI_MEDIUM, None).0.ceil() + 26.0)
        .sum::<f32>()
        + 4.0;
    if need <= room {
        return SegmentedControl::new(names, Some(at))
            .key(key.to_owned())
            .label(label)
            .fit()
            .look(theme.segmented())
            .on_pick(move |app: &mut App, at, _| pick(app, at))
            .build(&theme.kit);
    }
    let options: Vec<(&str, Option<usize>)> = names.iter().map(|it| (*it, None)).collect();
    crucible_kit::chips(look, label, &options, at, move |at| {
        let pick = pick.clone();
        move |app: &mut App| pick(app, at)
    })
    .key(key.to_owned())
}

/// A small picture beside words, as the navigation has them.
pub(super) fn sign(glyph: &'static rune::Icon, ink: Color) -> El {
    icon(glyph, size::ICON).color(ink).a11y_hidden()
}
