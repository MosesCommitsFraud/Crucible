//! What stands at the top of an issue: where it is, its state, its title, and who has to do with it.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Issue, IssueAct, IssueDetail, LinkKey, PullFacet};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, LoopSpec, Tx, col, icon, row, spacer, text};
use rune_kit::{Menu, MenuItem, Placement};

use super::SIDE;
use crate::app::App;
use crate::desk::panel::{small, who};
use crate::desk::people::{FACE, chip_of, choose, labels, line, none, values};
use crate::desk::{Field, On, rail, words};
use crate::issue_list::keeper::place;
use crate::issue_list::row::{sign, tags};
use crate::overview;
use crate::palette::View;
use crate::pull_list::filters::face;
use crate::pull_list::row::headline;
use crate::views::GAP;

/// `whole` says that nothing stands at the right of the page, so that all of it is said here.
pub fn head(
    app: &App,
    issue: &Issue,
    detail: Option<&IssueDetail>,
    whole: bool,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let editing = words::is_writing(app, On::Issue, &Field::Title);
    let title = if editing {
        words::title(app, On::Issue, look.texts.issue_title, look)
    } else {
        title(issue, detail, look)
    };
    let people = detail.filter(|_| whole).map(|it| people(app, issue, it, look, layer).mt(16.0));
    col()
        .key("head")
        .w_full()
        .px(SIDE)
        .pb(if whole { 4.0 } else { 12.0 })
        .child(crumbs(app, issue, detail, whole, look, layer))
        .child(title.mt(8.0))
        .child(meta(app, issue, detail, look).mt(10.0))
        .children(people)
}

fn crumbs(
    app: &App,
    issue: &Issue,
    detail: Option<&IssueDetail>,
    whole: bool,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let project = app.issues.viewing.map(|it| it.0);
    let scope =
        text(place(&issue.url).1.to_owned()).key("scope").font(font::SMALL_MEDIUM).color(t.muted_foreground);
    let (_, color, _) = sign(issue, look);
    let keeper = project.and_then(|it| app.keeper(it)).map(|it| it.name).unwrap_or_default();
    let said = texts.open_issue_on.replacen("{}", &issue.called(), 1).replacen("{}", &keeper, 1);
    let url = issue.url.clone();
    let number = row()
        .key("number")
        .h(size::TARGET)
        .min_w(size::TARGET)
        .gap(2.0)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("link")
        .label(said)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(text(issue.called()).key("name").font(font::SMALL_MEDIUM).color(color))
        .child(icon(&icons::EXTERNAL_LINK, 10.0).color(color).a11y_hidden())
        .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url)));
    let work = if app.issue_beside_chat() {
        Button::sign(&icons::MESSAGE_SQUARE_PLUS, texts.add_to_chat).kind(Kind::Ghost)
    } else {
        Button::new(texts.work_on_this).glyph(&icons::MESSAGE_SQUARE_PLUS).kind(Kind::Outline)
    };
    let work = work.sign_size(14.0).size(Size::Xs).build(look, App::work_on_issue).key("work");
    let key = project.map(|project| LinkKey { project, issue: true, number: issue.number });
    let busy = app.issues.refreshing;
    let again = Button::sign(&icons::REFRESH, texts.refresh_issue).kind(Kind::Ghost).size(Size::Xs);
    let again = again.sign_size(14.0).enabled(!busy).build(look, App::refresh_issue).key("again");
    let again = if busy { again.looping(LoopSpec::rotation(1.0)) } else { again };
    row()
        .key("crumbs")
        .w_full()
        .h(28.0)
        .gap(4.0)
        .center_y()
        .child(scope.truncate().shrink())
        .children((!issue.url.is_empty()).then_some(number))
        .child(spacer())
        .children(whole.then(|| state(app, issue, detail, look, layer)))
        .children(key.and_then(|it| linked_from(app, it, look)))
        .children(key.map(|it| link(app, it, look)))
        .child(work)
        .child(again)
}

/// Links it to the thread beside it, or to one the user chooses.
fn link(app: &App, key: LinkKey, look: &Look) -> El {
    let (linked, said) = app.link_words(key, look.texts);
    let glyph = if linked { &icons::LINK_2_OFF } else { &icons::LINK_2 };
    let link = Button::sign(glyph, said).kind(Kind::Ghost).size(Size::Xs).sign_size(14.0);
    link.build(look, move |app: &mut App, tx: &mut Tx| app.toggle_link(key, tx)).key("link")
}

/// How many threads are linked to it, if any are.
pub fn linked_from(app: &App, key: LinkKey, look: &Look) -> Option<El> {
    let count = app.threads_linked(key).len();
    let said = (look.texts.linked_from)(count);
    let count_said = count.to_string();
    let button = Button::new(&count_said).glyph(&icons::MESSAGE_SQUARE).sign_size(14.0);
    let button = button.kind(Kind::Ghost).size(Size::Xs).said(&said).help(&said);
    let show = move |app: &mut App, tx: &mut Tx| app.open_palette(Some(View::LinkedFrom(key)), tx);
    (count > 0).then(|| button.build(look, show).key("linked-from"))
}

/// The state, and what else it can be.
pub fn state(app: &App, issue: &Issue, detail: Option<&IssueDetail>, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (glyph, color, name) = sign(issue, look);
    let of = |closed, not_planned, duplicate| Issue { closed, not_planned, duplicate, ..Issue::default() };
    let close = |not_planned, duplicate| IssueAct::Close { not_planned, duplicate };
    let mut others: Vec<(Issue, IssueAct)> = Vec::new();
    if let Some(can) = detail.map(|it| it.can).filter(|it| it.close) {
        others.push((of(false, false, false), IssueAct::Reopen));
        others.push((of(true, false, false), close(false, false)));
        others.extend(can.reasons.then(|| (of(true, true, false), close(true, false))));
        others.extend(can.duplicate.then(|| (of(true, false, true), close(false, true))));
    }
    let now = |it: &Issue| {
        let same = (it.not_planned, it.duplicate) == (issue.not_planned, issue.duplicate);
        it.closed == issue.closed && (!it.closed || same)
    };
    others.retain(|it| !now(&it.0));
    if others.is_empty() {
        let name = text(name).key("name").font(font::SMALL_MEDIUM).color(t.foreground);
        let sign = icon(glyph, 14.0).color(color).a11y_hidden();
        return row().key("state").gap(4.0).center_y().child(sign).child(name);
    }
    let states = &app.issues.states;
    let said = texts.issue_state.replacen("{}", name, 1);
    let face = Button::new(name)
        .before(icon(glyph, 14.0).color(color).a11y_hidden())
        .after(&icons::CHEVRON_DOWN)
        .kind(Kind::Outline)
        .size(Size::Xs)
        .said(&said)
        .enabled(app.issues.acting.is_none())
        .on(states.is_open())
        .face(look);
    let menu = Menu::new("issue-state")
        .label(texts.issue_state_menu)
        .trigger(face)
        .placement(Placement::BottomEnd)
        .gutter(GAP)
        .open_state(states, |app: &mut App| &mut app.issues.states);
    let menu = others.into_iter().fold(menu, |menu, (it, act)| {
        let (glyph, color, name) = sign(&it, look);
        let lead = icon(glyph, 14.0).color(color).a11y_hidden();
        let item = MenuItem::new(name).key(name).lead(lead);
        menu.item(item.on_select(move |app: &mut App| app.act_on_issue(act.clone())))
    });
    menu.build(&look.theme.kit, layer)
}

fn title(issue: &Issue, detail: Option<&IssueDetail>, look: &Look) -> El {
    let name = headline(&issue.title, font::HEADLINE, look).key("name").role("heading");
    let whole = issue.title.clone();
    let edit = detail.is_some_and(|it| it.can.rename).then(|| {
        words::pencil(look, look.texts.edit_title, move |app: &mut App, tx: &mut Tx| {
            app.issues.desk.write(Field::Title, &whole);
            tx.focus_when_shown(words::TITLE, tx.focus_visible());
        })
    });
    row()
        .key("title")
        .w_full()
        .gap(4.0)
        .items_start()
        .hover_group()
        .child(name.wrap().wrap_anywhere().selectable(true).shrink())
        .children(edit.map(|it| it.mt(2.0)))
}

/// What belongs to it in a few words, with dots between.
pub fn dotted(parts: Vec<El>, look: &Look) -> El {
    let muted = look.theme.t.muted_foreground;
    let line = row().w_full().min_h(20.0).gap(6.0).center_y().flex_wrap();
    parts.into_iter().enumerate().fold(line, |line, (at, it)| {
        let dot =
            (at > 0).then(|| small("·", muted.alpha(muted.a * 0.5)).key(format!("dot-{at}")).a11y_hidden());
        line.children(dot).child(it)
    })
}

pub fn person(login: &str, look: &Look) -> El {
    let login = who(login);
    let name = text(login.to_owned()).key("name").font(font::SMALL_MEDIUM).color(look.theme.t.foreground);
    row()
        .key(format!("person-{login}"))
        .min_w(0.0)
        .shrink()
        .gap(6.0)
        .center_y()
        .child(face(look, login, FACE))
        .child(name.truncate().shrink())
}

fn meta(app: &App, issue: &Issue, detail: Option<&IssueDetail>, look: &Look) -> El {
    let (muted, texts) = (look.theme.t.muted_foreground, look.texts);
    let when = |words: &str, at| words.replacen("{}", &overview::ago(at, app.now, texts), 1);
    let said = |key: &str, said: String| small(said, muted).key(key.to_owned());
    let mut parts = vec![person(&issue.author, look)];
    parts.extend(issue.created.map(|at| said("opened", when(texts.issue_opened, at))));
    parts.extend(issue.ended.filter(|_| issue.closed).map(|at| said("closed", when(texts.issue_ended, at))));
    if let Some(detail) = detail {
        parts.extend(detail.kind.clone().map(|it| said("kind", it)));
        let can = detail.can;
        let read_only = !(can.comment || can.close || can.rename || can.give);
        parts.extend(read_only.then(|| said("read-only", texts.read_only.to_owned())));
    }
    dotted(parts, look).key("meta")
}

/// The button to change its labels or whose it is, if the user can.
fn picker(app: &App, detail: &IssueDetail, facet: PullFacet, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (glyph, said) = match facet {
        PullFacet::Labels => (&icons::TAG, look.texts.change_labels),
        _ => (&icons::USER_PLUS, look.texts.change_assignees),
    };
    detail.can.give.then(|| choose(app, On::Issue, facet, glyph, said, look, layer))
}

fn people(app: &App, issue: &Issue, detail: &IssueDetail, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let own = labels(app, On::Issue, &tags(issue), &issue.labels);
    let given = values(4.0)
        .children(own.is_empty().then(|| none(look)))
        .children(own.iter().map(|it| chip_of(it, look)))
        .children(picker(app, detail, PullFacet::Labels, look, layer));
    let people = values(6.0)
        .children(issue.assignees.is_empty().then(|| none(look)))
        .children(issue.assignees.iter().map(|it| person(it, look)))
        .children(picker(app, detail, PullFacet::Assignees, look, layer));
    col()
        .key("people")
        .w_full()
        .gap(8.0)
        .child(line("labels", &icons::TAG, texts.facet_labels, look).child(given))
        .child(line("assignees", &icons::USERS, texts.facet_assignees, look).child(people))
}

/// The same at the right of the page.
pub fn given(app: &App, issue: &Issue, detail: &IssueDetail, look: &Look, layer: &mut Vec<El>) -> [El; 2] {
    let texts = look.texts;
    let nobody = issue.assignees.is_empty().then(|| none(look));
    let all = issue.assignees.iter().map(|it| rail::person(it, look));
    let change = picker(app, detail, PullFacet::Assignees, look, layer);
    let people = rail::part("assignees", texts.facet_assignees, change, look, all.chain(nobody).collect());
    let own = labels(app, On::Issue, &tags(issue), &issue.labels);
    let chips = values(4.0)
        .children(own.is_empty().then(|| none(look)))
        .children(own.iter().map(|it| chip_of(it, look)));
    let change = picker(app, detail, PullFacet::Labels, look, layer);
    [people, rail::part("labels", texts.facet_labels, change, look, vec![chips])]
}
