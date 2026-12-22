//! Who reviews a pull request and what it is labelled with, and the lists to change either.

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size, skeleton};
use crucible_proto::{Label, Pull, PullDetail, PullFacet, Time};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Placement, Popover, TextInput};

use super::remarks::Outcome;
use super::{small, who};
use crate::app::App;
use crate::choice::search;
use crate::pull_list::filters::{face, label_color};
use crate::reason;

const FACE: f32 = 16.0;
const SEARCH: &str = "facet-search";

/// Somebody who is asked for a review or gave one, and what they said last.
struct Reviewer {
    login: String,
    said: Option<Outcome>,
    /// It was before the newest commit.
    stale: bool,
}

/// When the newest commit was made.
pub fn newest_commit(detail: &PullDetail) -> Time {
    detail.commits.iter().map(|it| it.at).max().unwrap_or_default()
}

fn reviewers(detail: &PullDetail) -> Vec<Reviewer> {
    let newest = newest_commit(detail);
    let mut all: Vec<Reviewer> = Vec::new();
    for it in &detail.reviewers {
        all.push(Reviewer { login: it.clone(), said: None, stale: false });
    }
    for remark in &detail.remarks {
        let Some(said) = Outcome::of(remark) else { continue };
        let known = all.iter_mut().find(|it| it.login.eq_ignore_ascii_case(&remark.author));
        let (said, stale) = (Some(said), remark.at < newest);
        match known {
            Some(it) => (it.said, it.stale) = (said, stale),
            None => all.push(Reviewer { login: remark.author.clone(), said, stale }),
        }
    }
    all
}

pub fn rows(app: &App, pull: &Pull, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let line = |key: &str, glyph: &'static Icon, name: &'static str| {
        let muted = look.theme.t.muted_foreground;
        let name = row()
            .key("name")
            .w(96.0)
            .gap(6.0)
            .center_y()
            .child(icon(glyph, 14.0).color(muted).a11y_hidden())
            .child(small(name, muted));
        row().key(key.to_owned()).w_full().min_h(size::TARGET).gap(8.0).center_y().child(name)
    };
    let values = |gap: f32| row().key("values").min_w(0.0).shrink().gap(gap).center_y().flex_wrap();
    let none = || small(texts.facet_none, look.theme.t.muted_foreground).key("none");
    let open = app.pulls.choosing;

    let reviewers = reviewers(detail);
    let asked: Vec<_> = detail.reviewers.clone();
    let faces =
        row().key("faces").gap(6.0).center_y().children(reviewers.iter().map(|it| reviewer(it, look)));
    let first = if reviewers.is_empty() { none() } else { faces };
    let picker =
        choose(app, PullFacet::Reviewers, &icons::USER_PLUS, texts.request_review, &asked, look, layer);
    let mut rows = vec![
        line("reviewers", &icons::USERS, texts.facet_reviewers)
            .child(values(6.0).child(first).children(picker)),
    ];

    let labels = labels(app, pull, detail);
    let chips = labels.iter().map(|it| chip_of(it, look));
    let picker =
        choose(app, PullFacet::Labels, &icons::TAG, texts.change_labels, &detail.labels, look, layer);
    let empty = labels.is_empty().then(none);
    let labels = values(4.0).children(empty).children(chips).children(picker);
    rows.push(line("labels", &icons::TAG, texts.facet_labels).child(labels));

    if !detail.assignees.is_empty() || open == Some(PullFacet::Assignees) {
        let said = texts.facet_change.replacen("{}", texts.facet_assignees, 1);
        let picker =
            choose(app, PullFacet::Assignees, &icons::USER_PLUS, &said, &detail.assignees, look, layer);
        let faces = detail.assignees.iter().map(|it| named_face(it, look));
        let empty = detail.assignees.is_empty().then(none);
        rows.push(
            line("assignees", &icons::USER_CHECK, texts.facet_assignees)
                .child(values(6.0).children(empty).children(faces).children(picker)),
        );
    }
    if detail.milestone.is_some() || open == Some(PullFacet::Milestone) {
        let said = texts.facet_change.replacen("{}", texts.facet_milestone, 1);
        let chosen: Vec<String> = detail.milestone.clone().into_iter().collect();
        let picker = choose(app, PullFacet::Milestone, &icons::MILESTONE, &said, &chosen, look, layer);
        let name = match chosen.first() {
            Some(it) => small(it.clone(), look.theme.t.foreground).key("milestone").truncate(),
            None => none(),
        };
        rows.push(
            line("milestone", &icons::MILESTONE, texts.facet_milestone)
                .child(values(6.0).child(name).children(picker)),
        );
    }
    rows
}

fn named_face(login: &str, look: &Look) -> El {
    row()
        .key(format!("face-{login}"))
        .role("img")
        .label(login.to_owned())
        .help(login.to_owned())
        .child(face(look, login, FACE))
}

/// The face of a reviewer, in a ring with a mark that says how they decided.
fn reviewer(it: &Reviewer, look: &Look) -> El {
    let login = who(&it.login);
    let Some(said) = it.said else { return named_face(login, look) };
    let ground = look.theme.t.background;
    // The ring is a little stronger than the words.
    let color = if said == Outcome::Approved { look.theme.t.success } else { said.color(look) };
    let color = if it.stale { color.mix(ground, 0.65) } else { color };
    let ring = el()
        .key("ring")
        .absolute(-2.0, -2.0)
        .size(FACE + 4.0, FACE + 4.0)
        .radius(FACE / 2.0 + 2.0)
        .border(2.0, color);
    // The mark is cut out of a disc, which is cut out of the ring.
    let mark = icon(said.mark(), 7.0).color(ground);
    let disc = row().size(10.0, 10.0).center().radius(5.0).fill(color).child(mark);
    let badge = row().key("mark").absolute(8.0, 8.0).size(12.0, 12.0).center().radius(6.0).fill(ground);
    let words = format!("{login}: {}", if it.stale { said.stale(look) } else { said.words(look) });
    row()
        .key(format!("face-{login}"))
        .size(FACE, FACE)
        .role("img")
        .label(words.clone())
        .help(words)
        .child(face(look, login, FACE))
        .child(ring)
        .child(badge.child(disc))
}

/// Those it has, in their colours as far as they are known.
fn labels(app: &App, pull: &Pull, detail: &PullDetail) -> Vec<Label> {
    let offered = app.pulls.options.iter().flatten().flat_map(|it| &it.tags);
    let known: Vec<&Label> = pull.labels.iter().chain(offered).collect();
    let of = |name: &String| {
        let found = known.iter().find(|it| it.name.eq_ignore_ascii_case(name));
        found.map_or_else(|| Label { name: name.clone(), ..Label::default() }, |it| (*it).clone())
    };
    detail.labels.iter().map(of).collect()
}

fn chip_of(label: &Label, look: &Look) -> El {
    let tone = label
        .color
        .map_or(crucible_kit::Tone::Secondary, |it| crucible_kit::Tone::Label(rune::Color::srgb(it)));
    let chip = crucible_kit::badge(look, tone, &label.name, false).key(format!("label-{}", label.name));
    let chip = chip.max_w(192.0);
    if label.about.is_empty() { chip } else { chip.help(label.about.clone()) }
}

impl App {
    /// What can be chosen for what is looked for, and whether it is.
    fn facet_choices(&self) -> Vec<(String, bool)> {
        let (Some(facet), Some(detail)) = (self.pulls.choosing, self.pulls.known()) else {
            return Vec::new();
        };
        let Some(Ok(options)) = &self.pulls.options else { return Vec::new() };
        let milestone: Vec<String> = detail.milestone.clone().into_iter().collect();
        let (names, chosen) = match facet {
            PullFacet::Reviewers => (&options.people, &detail.reviewers),
            PullFacet::Assignees => (&options.people, &detail.assignees),
            PullFacet::Labels => (&options.labels, &detail.labels),
            PullFacet::Milestone => (&options.milestones, &milestone),
        };
        let words = self.pulls.looks_for.text.trim().to_lowercase();
        // Those chosen that are not offered, such as a team, can still be taken away.
        let gone = chosen.iter().filter(|it| !names.contains(it));
        let author = self.viewed_pull().map(|it| it.author.as_str()).unwrap_or_default();
        let fits = |name: &&String| {
            name.to_lowercase().contains(&words) && !(facet == PullFacet::Reviewers && *name == author)
        };
        gone.chain(names).filter(fits).map(|it| (it.clone(), chosen.contains(it))).collect()
    }

    fn take_facet(&mut self, line: usize) {
        let chosen = self.facet_choices().into_iter().nth(line);
        if let (Some(facet), Some((name, on))) = (self.pulls.choosing, chosen) {
            self.edit_pull(facet, name, !on);
        }
    }

    fn facet_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let last = self.facet_choices().len().saturating_sub(1);
        let line = self.pulls.line.min(last);
        match key.key {
            Key::Escape => self.pulls.choosing = None,
            Key::Up | Key::Down => {
                let line = if key.key == Key::Up { line.saturating_sub(1) } else { (line + 1).min(last) };
                self.pulls.line = line;
                tx.scroll_into_view(format!("facet-{line}"));
            }
            Key::Enter => self.take_facet(line),
            _ => return false,
        }
        true
    }
}

/// The button to change one of them, with its list. Assignees and the milestone are offered in the menu.
fn choose(
    app: &App,
    facet: PullFacet,
    glyph: &'static Icon,
    said: &str,
    chosen: &[String],
    look: &Look,
    layer: &mut Vec<El>,
) -> Option<El> {
    let texts = look.texts;
    let open = app.pulls.choosing == Some(facet);
    let shown = matches!(facet, PullFacet::Reviewers | PullFacet::Labels) || open || !chosen.is_empty();
    let trigger = Button::sign(glyph, said).kind(Kind::Ghost).size(Size::Xs).sign_size(14.0).on(open);
    let trigger = trigger.build(look, move |app: &mut App, tx: &mut Tx| {
        app.choose_facet(facet);
        tx.focus_when_shown(SEARCH, false);
    });
    let mut popover = Popover::new(format!("choose-{facet:?}"))
        .trigger(trigger)
        .label(said)
        .open(open)
        .on_close(|app: &mut App| app.pulls.choosing = None)
        .placement(Placement::BottomStart)
        .padding(0.0)
        .width(288.0)
        .on_key(App::facet_key);
    if open {
        let words = match facet {
            PullFacet::Reviewers | PullFacet::Assignees => texts.search_people,
            PullFacet::Labels => texts.search_labels,
            PullFacet::Milestone => texts.search_milestones,
        };
        let field = TextInput::new(&app.pulls.looks_for)
            .label(words)
            .placeholder(words)
            .on_edit(|app: &mut App| {
                app.pulls.line = 0;
                &mut app.pulls.looks_for
            })
            .on_key_preview(App::facet_key);
        let list = list(app, facet, look);
        let body = col().w_full().child(search(field, SEARCH, true, look).px(12.0).pt(9.0)).child(list);
        popover = popover.child(body);
    }
    shown.then(|| popover.build(&look.theme.kit, layer))
}

fn list(app: &App, facet: PullFacet, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let note = |words: String| {
        row().key("note").w_full().padding(8.0).child(small(words, t.muted_foreground).wrap().shrink())
    };
    let options = match &app.pulls.options {
        None => {
            let ghost = |_| row().w_full().h(28.0).px(8.0).center_y().child(skeleton(look, 12.0));
            let ghosts = (0..4).map(ghost);
            return col().key("list").w_full().py(4.0).role("status").label(texts.loading).children(ghosts);
        }
        Some(Err(failure)) => return note(reason::said(failure, texts)),
        Some(Ok(options)) => options,
    };
    let choices = app.facet_choices();
    if choices.is_empty() {
        let people = matches!(facet, PullFacet::Reviewers | PullFacet::Assignees);
        let looked = !app.pulls.looks_for.text.trim().is_empty();
        let words = match (people, looked) {
            (true, false) => texts.nobody_has_access,
            (true, true) => texts.nobody_matches,
            (false, _) if facet == PullFacet::Milestone => texts.facet_nothing,
            (false, false) => texts.repository_no_labels,
            (false, true) => texts.no_label_matches,
        };
        return note(words.to_owned());
    }
    let line = app.pulls.line.min(choices.len() - 1);
    let rows = choices.into_iter().enumerate().map(|(at, (name, on))| {
        let sign = match facet {
            PullFacet::Reviewers | PullFacet::Assignees => Some(face(look, &name, FACE)),
            PullFacet::Labels => {
                let label = options.tags.iter().find(|it| it.name == name).cloned().unwrap_or_default();
                Some(el().size(10.0, 10.0).radius(5.0).fill(label_color(look, &label)).a11y_hidden())
            }
            PullFacet::Milestone => None,
        };
        let tick = on.then(|| icon(&icons::CHECK, 14.0).key("tick").color(t.foreground).a11y_hidden());
        let row = row()
            .key(format!("facet-{at}"))
            .w_full()
            .h(28.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(4.0)
            .hover(t.accent)
            .cursor(Cursor::Pointer)
            .role("option")
            .label(name.clone())
            .a11y_selected(on)
            .keeps_focus()
            .children(sign)
            .child(text(name).key("name").font(font::UI).color(t.foreground).truncate().shrink())
            .child(spacer())
            .children(tick)
            .on_press(move |app: &mut App| app.take_facet(at));
        if at == line { row.fill(t.accent) } else { row }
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
