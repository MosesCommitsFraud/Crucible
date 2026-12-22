//! The page about the threads' own worktrees: where they are made and from what, what their branches are called, and
//! when they and other things nobody needs go. What takes how much space is at its end.

use crucible_kit::{Button, Kind, Look, Size, ground, well};
use crucible_proto::{Clearing, Keep, OwnClearing, Submodules, Trees};
use crucible_theme::{font, icons};
use rune::{El, Tx, row, text};
use rune_kit::{NumberField, NumberFieldState, TextInput};

use super::lines::{Pick, held, line_with, put_back, switch};
use super::looks::fold::{fold, folded, section};
use super::scope::{self, Origin};
use super::{branches, group, setting};
use crate::app::App;
use crate::overview;
use crate::reason::said;
use crate::storage::{self, bytes};
use crate::trees::After;

const HEIGHT: f32 = 28.0;
const CHOICE: f32 = 160.0;

const SUBMODULES: [Submodules; 3] = [Submodules::All, Submodules::Top, Submodules::None];
const KEEPS: [Keep; 3] = [Keep::Any, Keep::Changes, Keep::Tracked];

pub fn page(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, all) = (look.texts, app.scope().is_none());
    // What a project cannot do differently is only shown there.
    let fixed = Look { fixed: (!all).then_some(texts.set_for_all), ..look.clone() };
    let mut page = vec![scope::sentence(app, look, layer), creation(app, look, layer)];
    page.extend(branches(app, &fixed, layer));
    page.push(clearing(app, look, layer));
    if all {
        page.push(artifacts(app, look));
        page.extend(now(app, look));
        let known = app.storage.folders.as_ref().map(|it| it.iter().map(|it| it.bytes).sum::<u64>());
        let summary = known.map(|it| format!("{} {}", bytes(it, texts), texts.of_builds)).unwrap_or_default();
        let title = ("space", texts.storage, summary.as_str());
        page.push(section(app, look, title, || storage::page(app, look, room, layer), |it| &mut it.space));
    }
    page
}

/// Where a value comes from, and the way back to the one that would be there without it.
fn signs(
    app: &App,
    look: &Look,
    layer: &mut Vec<El>,
    origin: Origin,
    back: Option<fn(&mut App, &mut Tx)>,
) -> El {
    let reset = back.map(|it| put_back(look, it));
    row().key("signs").gap(6.0).center_y().child(origin.sign(app, look, layer)).children(reset)
}

fn creation(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let place = app.scope().is_none().then(|| place(app, look));
    let rows = [
        remote(app, look, layer),
        fold(app, look, vec![submodules(app, look, layer)], |it| &mut it.creation),
    ];
    group(look, "creation", Some(look.texts.creation), place.into_iter().chain(rows).collect())
}

/// The folder new ones are made in.
fn place(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let back = |app: &mut App, _: &mut Tx| {
        app.set_trees(|it| it.folder = String::new());
        app.trees_folder = rune::TextEdit::new("");
    };
    let reset = (!app.state.trees.folder.is_empty()).then(|| put_back(look, back));
    let field = TextInput::new(&app.trees_folder)
        .label(texts.trees_place)
        .placeholder(texts.usual_place)
        .on_edit(|app: &mut App| &mut app.trees_folder)
        .on_submit(|app: &mut App, _| app.keep_trees_folder())
        .build(&look.theme.kit)
        .key("folder")
        .w(215.0)
        .h(32.0)
        .fill(ground(look))
        .border(1.0, look.theme.t.input);
    // What was typed counts as soon as one is somewhere else.
    let field =
        row().key("field").child(field).on_focus_within_change(|app: &mut App, within, _: &mut Tx| {
            if !within {
                app.keep_trees_folder();
            }
        });
    line_with(look, texts.trees_place, Some(texts.trees_place_detail), reset)
        .key("place")
        .child(held(look, field))
}

fn remote(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, trees, own) = (look.texts, &app.state.trees, app.own_trees());
    let usual = Trees::default().remote;
    let said = |it: bool| if it { texts.on } else { texts.off }.to_owned();
    let origin = Origin {
        key: "origin-remote",
        own: own.and_then(|it| it.remote).map(said),
        all: (trees.remote != usual).then(|| said(trees.remote)),
        usual: said(usual),
        others: app.others_say(&trees.projects, |it| it.remote.map(said)),
        clear: |app| app.set_trees(|it| it.projects.values_mut().for_each(|it| it.remote = None)),
    };
    let set = own.map_or(trees.remote != usual, |it| it.remote.is_some());
    let back: fn(&mut App, &mut Tx) = |app, _| match app.scope() {
        Some(project) => app.change_own_trees(project, |it| it.remote = None),
        None => app.set_trees(|it| it.remote = Trees::default().remote),
    };
    let switch = switch(look, texts.trees_remote, trees.of(app.scope()).0, |app, at, _| match app.scope() {
        Some(project) => app.change_own_trees(project, |it| it.remote = Some(at == 1)),
        None => app.set_trees(|it| it.remote = at == 1),
    });
    let signs = signs(app, look, layer, origin, set.then_some(back));
    line_with(look, texts.trees_remote, Some(texts.trees_remote_detail), Some(signs))
        .key("remote")
        .hover_group()
        .child(switch)
}

fn submodules(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, trees, own) = (look.texts, &app.state.trees, app.own_trees());
    let names = [texts.submodules_all, texts.submodules_top, texts.submodules_none];
    let place = |it: Submodules| SUBMODULES.iter().position(|other| *other == it).unwrap_or(0);
    let said = |it: Submodules| names[place(it)].to_owned();
    let usual = Submodules::default();
    let origin = Origin {
        key: "origin-submodules",
        own: own.and_then(|it| it.submodules).map(said),
        all: (trees.submodules != usual).then(|| said(trees.submodules)),
        usual: said(usual),
        others: app.others_say(&trees.projects, |it| it.submodules.map(said)),
        clear: |app| app.set_trees(|it| it.projects.values_mut().for_each(|it| it.submodules = None)),
    };
    let set = own.map_or(trees.submodules != usual, |it| it.submodules.is_some());
    let back: fn(&mut App, &mut Tx) = |app, _| match app.scope() {
        Some(project) => app.change_own_trees(project, |it| it.submodules = None),
        None => app.set_trees(|it| it.submodules = Submodules::default()),
    };
    let field = Pick {
        key: "submodules",
        name: texts.trees_submodules,
        detail: None,
        choices: &names,
        chosen: Some(place(trees.of(app.scope()).1)),
        usual: 0,
        wide: CHOICE,
        picture: None,
    };
    let field = field.field(app, look, layer, |app: &mut App, at, _| {
        let which = SUBMODULES[at.min(SUBMODULES.len() - 1)];
        match app.scope() {
            Some(project) => app.change_own_trees(project, |it| it.submodules = Some(which)),
            None => app.set_trees(|it| it.submodules = which),
        }
    });
    let detail = if own.is_some() { texts.trees_submodules_here } else { texts.trees_submodules_detail };
    let signs = signs(app, look, layer, origin, set.then_some(back));
    line_with(look, texts.trees_submodules, Some(detail), Some(signs))
        .key("submodules")
        .hover_group()
        .child(field)
}

/// When worktrees go on their own.
fn clearing(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let rules = app.state.trees.of(app.scope()).2;
    let on_off = [texts.off, texts.on];
    let row = |key: &str, (name, detail): (&str, &str), now: bool, choose: fn(&mut App, usize, &mut Tx)| {
        setting(look, key, name, Some(detail), &on_off, (Some(now.into()), None), choose)
    };
    let own = app.scope().map(|project| (project, app.own_trees().and_then(|it| it.clearing)));
    let mut rows: Vec<_> = own.map(|it| own_rules(app, it.1, look, layer)).into_iter().collect();
    if own.is_none_or(|it| matches!(it.1, Some(OwnClearing::Rules(_)))) {
        let deleted = (texts.clears_deleted, texts.clears_deleted_detail);
        let merged = (texts.clears_merged, texts.clears_merged_detail);
        let unchanged = (texts.clears_unchanged, texts.clears_unchanged_detail);
        rows.push(row("deleted", deleted, rules.deleted, |app, at, _| {
            app.change_clearing(|it| it.deleted = at == 1);
        }));
        rows.push(row("merged", merged, rules.merged, |app, at, _| {
            app.change_clearing(|it| it.merged = at == 1);
        }));
        rows.push(days(app, look, "idle", After::Idle, (texts.clears_idle, texts.clears_idle_detail)));
        let settled = (texts.clears_settled, texts.clears_settled_detail);
        let mut more = vec![
            days(app, look, "settled", After::Settled, settled),
            row("unchanged", unchanged, rules.unchanged, |app, at, _| {
                app.change_clearing(|it| it.unchanged = at == 1);
            }),
            keep(app, rules, look, layer),
        ];
        if own.is_none() {
            let builds = (texts.clears_builds, texts.clears_builds_detail);
            more.push(days(app, look, "builds", After::Builds, builds));
        }
        rows.push(fold(app, look, more, |it| &mut it.clearing));
    }
    // Build folders go in all projects or in none, but a project can keep its own.
    let project = own.and_then(|it| app.state.projects.get(&it.0)).filter(|_| app.state.terms.clean > 0);
    if let Some(project) = project {
        let builds = (texts.clears_builds, texts.clears_builds_here);
        rows.push(row("builds-here", builds, !project.keep_builds, |app, at, _| {
            if let Some(project) = app.scope() {
                app.keep_builds(project, at == 0);
            }
        }));
    }
    group(look, "clearing", Some(texts.clearing), rows)
}

fn own_rules(app: &App, own: Option<OwnClearing>, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let (at, detail) = match own {
        None => (0, texts.clears_as_all_detail),
        Some(OwnClearing::Never) => (1, texts.clears_never_detail),
        Some(OwnClearing::Rules(_)) => (2, texts.clears_own_detail),
    };
    let field = Pick {
        key: "own-clearing",
        name: texts.clears_itself,
        detail: None,
        choices: &[texts.inherit, texts.off, texts.own_rules],
        chosen: Some(at),
        usual: 0,
        wide: CHOICE,
        picture: None,
    };
    let field = field.field(app, look, layer, |app: &mut App, at, _| {
        let Some(project) = app.scope() else { return };
        // The rules of its own start as those it had until now.
        let now = app.state.trees.of(Some(project)).2;
        let next = [None, Some(OwnClearing::Never), Some(OwnClearing::Rules(now))];
        app.change_own_trees(project, |it| it.clearing = next[at.min(next.len() - 1)]);
    });
    line_with(look, texts.clears_itself, Some(detail), None).key("own-clearing").child(field)
}

fn keep(app: &App, rules: Clearing, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let details = [texts.keeps_any_detail, texts.keeps_changes_detail, texts.keeps_tracked_detail];
    let at = KEEPS.iter().position(|it| *it == rules.keep).unwrap_or(1);
    let field = Pick {
        key: "keep",
        name: texts.clears_keep,
        detail: None,
        choices: &[texts.keeps_any, texts.keeps_changes, texts.keeps_tracked],
        chosen: Some(at),
        usual: 1,
        wide: CHOICE,
        picture: None,
    };
    let field = field.field(app, look, layer, |app: &mut App, at, _| {
        app.change_clearing(|it| it.keep = KEEPS[at.min(KEEPS.len() - 1)]);
    });
    line_with(look, texts.clears_keep, Some(details[at]), None).key("keep").child(field)
}

/// Something that goes after a number of days, with a switch for never.
fn days(app: &App, look: &Look, key: &str, after: After, (name, detail): (&str, &str)) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let draft = app.draft_days.filter(|it| it.after == after).map(|it| it.days);
    let now = draft.or(app.goes_after(after));
    let field = now.map(|now| {
        let empty = NumberFieldState::empty();
        let state = app.days.get(&after).unwrap_or(&empty);
        let typed = state.is_focused().then(|| state.text().to_owned());
        let written = typed.unwrap_or_else(|| now.to_string());
        let digits = rune::text::measure(&written, &[], font::UI, None).0.ceil() + 18.0;
        let number = NumberField::new(state)
            .controlled_value(Some(now.into()))
            .label(format!("{name}, {}", texts.unit_days))
            .range(after.least().into()..=Clearing::LONGEST.into())
            .step(1.0)
            .integer()
            .allow_empty(false)
            .plain()
            .on_edit(move |app: &mut App| app.days_field(after))
            .on_commit(move |app: &mut App, days| {
                if let Some(days) = days {
                    app.let_go_after(after, Some(days as u32));
                }
            })
            .build(&look.theme.kit)
            .key(after.field())
            .size(digits, HEIGHT - 2.0)
            .no_focus_ring();
        let step = |key: &'static str, glyph, said: &str, next: u32| {
            let said = said.replace("{}", name);
            let button = Button::sign(glyph, &said).kind(Kind::Ghost).size(Size::Xs).enabled(next != now);
            button.build(look, move |app: &mut App| app.step_days(after, next)).key(key)
        };
        let unit = (texts.unit_words_one, texts.unit_words);
        let unit = if now == 1 { unit.0 } else { unit.1 }.split(' ').nth(2).unwrap_or_default();
        let unit = text(unit).key("unit").font(font::SMALL).color(t.foreground).pr(8.0).a11y_hidden();
        well(look)
            .key("amounts")
            .h(HEIGHT)
            .px(5.0)
            .focus_within_ring(2.0, 0.0, look.focus)
            .focus_within_ring_except("less")
            .focus_within_ring_except("more")
            .child(step("less", &icons::MINUS, texts.days_less, now.saturating_sub(1).max(after.least())))
            // It stands right before its unit.
            .child(row().key("number").min_w(44.0).justify_end().child(number))
            .child(unit)
            .child(step("more", &icons::PLUS, texts.days_more, (now + 1).min(Clearing::LONGEST)))
    });
    let field = field.unwrap_or_else(|| {
        text(texts.off).key("off").font(font::SMALL).color(t.muted_foreground).a11y_hidden()
    });
    let on = now.is_some();
    let switch = switch(look, name, on, move |app, at, tx| app.switch_days(after, at == 1, tx));
    let both = row().key("days").gap(12.0).center_y().child(field).child(switch);
    let both = both.on_focus_within_change(move |app: &mut App, within, _: &mut Tx| {
        if !within {
            app.left_days(after);
        }
    });
    line_with(look, name, Some(detail), None).key(key.to_owned()).child(both)
}

/// What else piles up.
fn artifacts(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let states = storage::states_said(app, texts);
    let rows = vec![
        days(app, look, "shots", After::Shots, (texts.clears_shots, texts.clears_shots_detail)),
        days(app, look, "logs", After::Logs, (texts.clears_logs, texts.clears_logs_detail)),
        days(app, look, "states", After::States, (texts.clears_states, &states)),
    ];
    group(look, "artifacts", Some(texts.artifacts), rows)
}

/// Does right now what the rules say, and shows what came of it the last time.
fn now(app: &App, look: &Look) -> Vec<El> {
    let (t, texts, storage) = (&look.theme.t, look.texts, &app.storage);
    let on = app.clears_anything();
    let when = |at| match overview::span(at, app.now) {
        Some(span) => texts.ago.replace("{}", &span),
        None => texts.just_now.to_owned(),
    };
    let detail = match storage.cleared {
        _ if !on => texts.clears_nothing.to_owned(),
        None => texts.never_cleared.to_owned(),
        Some(it) => {
            texts.cleared_last.replace("{when}", &when(it.at)).replace("{bytes}", &bytes(it.bytes, texts))
        }
    };
    let name = if storage.clearing { texts.clearing_now } else { texts.clear_now };
    let button = Button::new(name).kind(Kind::Outline).size(Size::Sm).enabled(on && !storage.clearing);
    let button = button.build(look, |app: &mut App| app.clear_now()).key("clear");
    let line = line_with(look, texts.clear_now, Some(&detail), None).key("now").child(button);
    let head = group(look, "clear", Some(texts.clearing), vec![line]);
    let Some(last) = storage.cleared else { return vec![head] };
    let lines = storage.tidied.iter().enumerate().map(|(index, it)| {
        let what = match &it.kept {
            Some(kept) => format!("{}: {}", texts.stays, said(kept, texts)),
            None => format!("{}: {}", texts.deleted, bytes(it.bytes, texts)),
        };
        let about = format!("{what}\n{}", it.path);
        let named = it.path.rsplit(['/', '\\']).find(|it| !it.is_empty()).unwrap_or(&it.path);
        let when = text(when(it.at)).key("when").font(font::SMALL).color(t.muted_foreground);
        line_with(look, named, Some(&about), None).key(format!("tidied-{index}")).child(when)
    });
    let mut lines: Vec<_> = lines.collect();
    if lines.is_empty() {
        lines.push(
            text(texts.nothing_to_clear)
                .key("none")
                .font(font::SMALL)
                .color(t.muted_foreground)
                .px(16.0)
                .py(12.0),
        );
    }
    let counts = texts.cleared_counts.replace("{removed}", &last.removed.to_string());
    let counts = counts.replace("{kept}", &last.kept.to_string());
    let last = folded(app, look, ("last-run", texts.last_run, &counts), lines, |it| &mut it.last_run);
    vec![head.pb(10.0), last]
}
