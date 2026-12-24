//! People and labels: how they stand on such a page, and the lists to choose them from.

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size, skeleton};
use crucible_proto::{Label, PullFacet};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Placement, Popover, TextInput};

use super::On;
use super::panel::small;
use crate::app::App;
use crate::choice::search;
use crate::pull_list::filters::{face, label_color};
use crate::reason;

pub const FACE: f32 = 16.0;
const SEARCH: &str = "facet-search";

/// A line that says what of it follows.
pub fn line(key: &str, glyph: &'static Icon, name: &'static str, look: &Look) -> El {
    let muted = look.theme.t.muted_foreground;
    let name = row()
        .key("name")
        .w(96.0)
        .gap(6.0)
        .center_y()
        .child(icon(glyph, 14.0).color(muted).a11y_hidden())
        .child(small(name, muted));
    row().key(key.to_owned()).w_full().min_h(size::TARGET).gap(8.0).center_y().child(name)
}

pub fn values(gap: f32) -> El {
    row().key("values").min_w(0.0).shrink().gap(gap).center_y().flex_wrap()
}

pub fn none(look: &Look) -> El {
    small(look.texts.facet_none, look.theme.t.muted_foreground).key("none")
}

pub fn named_face(login: &str, look: &Look) -> El {
    row()
        .key(format!("face-{login}"))
        .role("img")
        .label(login.to_owned())
        .help(login.to_owned())
        .child(face(look, login, FACE))
}

/// The labels with these names, in their colours as far as they are known.
pub fn labels(app: &App, on: On, own: &[Label], names: &[String]) -> Vec<Label> {
    let offered = app.desk(on).options.iter().flatten().flat_map(|it| &it.tags);
    let known: Vec<&Label> = own.iter().chain(offered).collect();
    let of = |name: &String| {
        let found = known.iter().find(|it| it.name.eq_ignore_ascii_case(name));
        found.map_or_else(|| Label { name: name.clone(), ..Label::default() }, |it| (*it).clone())
    };
    names.iter().map(of).collect()
}

/// A label: its colour as a dot, and its name.
pub fn chip_of(label: &Label, look: &Look) -> El {
    let t = &look.theme.t;
    let dot = el().size(6.0, 6.0).radius(3.0).fill(label_color(look, label)).a11y_hidden();
    let chip = row()
        .key(format!("label-{}", label.name))
        .h(20.0)
        .max_w(192.0)
        .pr(6.0)
        .gap(6.0)
        .center_y()
        .child(dot)
        .child(small(label.name.clone(), t.muted_foreground).truncate().shrink());
    if label.about.is_empty() { chip } else { chip.help(label.about.clone()) }
}

impl App {
    /// What can be chosen for what is looked for, and whether it is.
    fn facet_choices(&self, on: On) -> Vec<(String, bool)> {
        let desk = self.desk(on);
        let (Some(facet), Some(Ok(options))) = (desk.choosing, &desk.options) else { return Vec::new() };
        let names = match facet {
            PullFacet::Reviewers | PullFacet::Assignees => &options.people,
            PullFacet::Labels => &options.labels,
            PullFacet::Milestone => &options.milestones,
        };
        let chosen = self.given(on, facet);
        let words = desk.looks_for.text.trim().to_lowercase();
        // Those chosen that are not offered, such as a team, can still be taken away.
        let gone = chosen.iter().filter(|it| !names.contains(it));
        let author = self.viewed_pull().map(|it| it.author.as_str()).unwrap_or_default();
        let fits = |name: &&String| {
            name.to_lowercase().contains(&words) && !(facet == PullFacet::Reviewers && *name == author)
        };
        gone.chain(names).filter(fits).map(|it| (it.clone(), chosen.contains(it))).collect()
    }

    fn take_facet(&mut self, on: On, line: usize) {
        let chosen = self.facet_choices(on).into_iter().nth(line);
        if let (Some(facet), Some((name, has))) = (self.desk(on).choosing, chosen) {
            self.give(on, facet, name, !has);
        }
    }

    fn facet_key(&mut self, on: On, key: &KeyEvent, tx: &mut Tx) -> bool {
        let last = self.facet_choices(on).len().saturating_sub(1);
        let line = self.desk(on).line.min(last);
        match key.key {
            Key::Escape => self.desk_mut(on).choosing = None,
            Key::Up | Key::Down => {
                let line = if key.key == Key::Up { line.saturating_sub(1) } else { (line + 1).min(last) };
                self.desk_mut(on).line = line;
                tx.scroll_into_view(format!("facet-{line}"));
            }
            Key::Enter => self.take_facet(on, line),
            _ => return false,
        }
        true
    }
}

/// The button to change one of them, with its list.
pub fn choose(
    app: &App,
    on: On,
    facet: PullFacet,
    glyph: &'static Icon,
    said: &str,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let texts = look.texts;
    let open = app.desk(on).choosing == Some(facet);
    let trigger = Button::sign(glyph, said).kind(Kind::Ghost).size(Size::Xs).sign_size(14.0).on(open);
    let trigger = trigger.build(look, move |app: &mut App, tx: &mut Tx| {
        app.choose_facet(on, facet);
        tx.focus_when_shown(SEARCH, false);
    });
    let mut popover = Popover::new(format!("choose-{facet:?}"))
        .trigger(trigger)
        .label(said)
        .open(open)
        .on_close(move |app: &mut App| app.desk_mut(on).choosing = None)
        .placement(Placement::BottomStart)
        .padding(0.0)
        .width(288.0)
        .on_key(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| app.facet_key(on, key, tx));
    if open {
        let words = match facet {
            PullFacet::Reviewers | PullFacet::Assignees => texts.search_people,
            PullFacet::Labels => texts.search_labels,
            PullFacet::Milestone => texts.search_milestones,
        };
        let field = TextInput::new(&app.desk(on).looks_for)
            .label(words)
            .placeholder(words)
            .on_edit(move |app: &mut App| {
                let desk = app.desk_mut(on);
                desk.line = 0;
                &mut desk.looks_for
            })
            .on_key_preview(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| app.facet_key(on, key, tx));
        let list = list(app, on, facet, look);
        let body = col().w_full().child(search(field, SEARCH, true, look).px(12.0).pt(9.0)).child(list);
        popover = popover.child(body);
    }
    popover.build(&look.theme.kit, layer)
}

fn list(app: &App, on: On, facet: PullFacet, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let note = |words: String| {
        row().key("note").w_full().padding(8.0).child(small(words, t.muted_foreground).wrap().shrink())
    };
    let options = match &app.desk(on).options {
        None => {
            let ghost = |_| row().w_full().h(28.0).px(8.0).center_y().child(skeleton(look, 12.0));
            let ghosts = (0..4).map(ghost);
            return col().key("list").w_full().py(4.0).role("status").label(texts.loading).children(ghosts);
        }
        Some(Err(failure)) => return note(reason::said(failure, texts)),
        Some(Ok(options)) => options,
    };
    let choices = app.facet_choices(on);
    if choices.is_empty() {
        let people = matches!(facet, PullFacet::Reviewers | PullFacet::Assignees);
        let looked = !app.desk(on).looks_for.text.trim().is_empty();
        let words = match (people, looked) {
            (true, false) if on != On::Pull => texts.nobody_assignable,
            (true, false) => texts.nobody_has_access,
            (true, true) => texts.nobody_matches,
            (false, _) if facet == PullFacet::Milestone => texts.facet_nothing,
            (false, false) if on != On::Pull => texts.tracker_no_labels,
            (false, false) => texts.repository_no_labels,
            (false, true) => texts.no_label_matches,
        };
        return note(words.to_owned());
    }
    let line = app.desk(on).line.min(choices.len() - 1);
    let rows = choices.into_iter().enumerate().map(|(at, (name, has))| {
        let sign = match facet {
            PullFacet::Reviewers | PullFacet::Assignees => Some(face(look, &name, FACE)),
            PullFacet::Labels => {
                let label = options.tags.iter().find(|it| it.name == name).cloned().unwrap_or_default();
                Some(el().size(10.0, 10.0).radius(5.0).fill(label_color(look, &label)).a11y_hidden())
            }
            PullFacet::Milestone => None,
        };
        let tick = has.then(|| icon(&icons::CHECK, 14.0).key("tick").color(t.foreground).a11y_hidden());
        let row = row()
            .key(format!("facet-{at}"))
            .w_full()
            .h(28.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover_fill(look.theme.calm.rest)
            .cursor(Cursor::Pointer)
            .role("option")
            .label(name.clone())
            .a11y_selected(has)
            .keeps_focus()
            .children(sign)
            .child(text(name).key("name").font(font::UI).color(t.foreground).truncate().shrink())
            .child(spacer())
            .children(tick)
            .on_press(move |app: &mut App| app.take_facet(on, at));
        if at == line { row.fill(look.theme.calm.rest) } else { row }
    });
    col()
        .key("list")
        .w_full()
        .max_h(288.0)
        .px(4.0)
        .py(4.0)
        .role("listbox")
        .scroll(ScrollSpec::default())
        .children(rows)
}
