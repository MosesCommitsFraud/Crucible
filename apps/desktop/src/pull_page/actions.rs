//! What can be done with a pull request as a whole: the button for what comes next, and the menus beside it.

use crucible_kit::{Button, Kind, Look, Size, Tone, badge, spinner};
use crucible_proto::{
    LinkKey, MergeAct, MergeBox, MergeState, Merging, Pull, PullAct, PullDetail, PullFacet, PullState,
    QueueAct, Reviewed,
};
use crucible_theme::icons;
use rune::{El, Icon, Tx, icon, row};
use rune_kit::{Menu, MenuItem, Placement};

use super::approve::{approve, has_approved};
use super::stands::whole;
use super::{Stand, asks};
use crate::app::App;
use crate::desk::On;
use crate::issue_page::linked_from;
use crate::pull_list::need::Need;
use crate::pulls::{Armed, Start};
use crate::views::{GAP, rule};

/// The menus that open here and in the parts below.
pub const PLACES: usize = 0;
pub const MORE: usize = 1;
pub const SHOWN: usize = 2;
pub const SCOPES: usize = 3;
pub const VERDICTS: usize = 4;

pub fn way_words(way: Merging, look: &Look) -> &'static str {
    match way {
        Merging::Squash => look.texts.merge_by_squash,
        Merging::Merge => look.texts.merge,
        Merging::Rebase => look.texts.merge_by_rebase,
    }
}

/// How it is merged: as chosen here, or as the user usually does.
fn way(app: &App, merge: &MergeBox) -> Option<Merging> {
    let way = app.pulls.way.or_else(|| app.usual_merge(app.pulls.viewing.map(|it| it.0)));
    way.filter(|it| merge.ways.contains(it)).or(merge.ways.first().copied())
}

pub fn actions(
    app: &App,
    pull: &Pull,
    detail: Option<&PullDetail>,
    look: &Look,
    wide: f32,
    layer: &mut Vec<El>,
) -> El {
    let private = pull.private.then(|| {
        let lock = icon(&icons::LOCK, 12.0).color(look.theme.t.foreground).a11y_hidden();
        let words = badge(look, Tone::Outline, look.texts.private, false);
        row().key("private").gap(4.0).center_y().child(lock).child(words)
    });
    let key = key(app);
    // While the sentence below the name is in sight, they stand in it.
    let calls = app.pulls.scrolled.then(|| calls(app, pull, detail, look, wide, wide >= 480.0));
    row()
        .key("acts")
        .gap(4.0)
        .center_y()
        .children(private)
        .children(key.and_then(|it| linked_from(app, it, look)))
        .children(calls.into_iter().flatten())
        .children(
            (waits_for_all(pull) && !is_own(app)).then(|| places(app, pull, look, wide >= 560.0, layer)),
        )
        .child(more(app, pull, detail, look, layer))
}

/// What most people do next: say what they think of it, and what brings it further. `words` stand on the buttons
/// where there is room.
pub fn calls(
    app: &App,
    pull: &Pull,
    detail: Option<&PullDetail>,
    look: &Look,
    wide: f32,
    words: bool,
) -> Vec<El> {
    // Whoever is asked for a review says what they think of it first.
    let asked = Need::of(&whole(app, pull, detail)) == Some(Need::Review)
        && !detail.is_some_and(|it| has_approved(app, it));
    let approve = detail.and_then(|it| approve(app, pull, it, asked || !can_merge(pull, it), words, look));
    let main = !asked || approve.is_none();
    approve.into_iter().chain(first(app, pull, detail, look, (wide, words), main)).collect()
}

fn key(app: &App) -> Option<LinkKey> {
    app.pulls.viewing.map(|(project, number)| LinkKey { project, issue: false, number })
}

/// Whether the chat beside it works on its branch already.
fn is_own(app: &App) -> bool {
    let own = app.project().zip(app.shown_pull().map(|it| it.number));
    app.pull_beside_chat() && own.is_some() && own == app.pulls.viewing
}

fn waits_for_all(pull: &Pull) -> bool {
    matches!(pull.state, PullState::Open | PullState::Draft)
}

/// Whether the next step is to merge it.
fn can_merge(pull: &Pull, detail: &PullDetail) -> bool {
    let free = |it: &MergeBox| {
        it.state != MergeState::Conflicts && it.auto.is_none() && !it.queued && !it.ways.is_empty()
    };
    pull.state == PullState::Open && !pull.conflicts && detail.merge.as_deref().is_some_and(free)
}

/// The next step: what most people want of it as it is now. `main` is whether merging is what comes next here.
fn first(
    app: &App,
    pull: &Pull,
    detail: Option<&PullDetail>,
    look: &Look,
    (wide, words): (f32, bool),
    main: bool,
) -> Option<El> {
    let texts = look.texts;
    match pull.state {
        PullState::Merged => return Some(badge(look, Tone::Info, texts.pulls_merged, false).key("state")),
        PullState::Closed => return Some(badge(look, Tone::Error, texts.pulls_closed, false).key("state")),
        PullState::Open | PullState::Draft => {}
    }
    let detail = detail?;
    let button = |said: &'static str, glyph: &'static Icon| {
        let button =
            if words { Button::new(said).glyph(glyph).sign_size(14.0) } else { Button::sign(glyph, said) };
        button.size(Size::Xs)
    };
    let busy = app.pulls.merging.is_some() || app.pulls.acting.is_some();
    let conflicts = |it: &MergeBox| it.state == MergeState::Conflicts;
    if pull.conflicts || detail.merge.as_deref().is_some_and(conflicts) {
        let preparing = app.pulls.starting.is_some();
        let said = if preparing { texts.preparing } else { texts.resolve_conflicts };
        let resolve = button(said, &icons::GIT_MERGE).kind(Kind::DestructiveOutline).enabled(!preparing);
        let resolve = resolve.build(look, |app: &mut App, tx: &mut Tx| {
            app.hand_pull_over(Start::Work, asks::conflicts, tx);
        });
        return Some(resolve.key("first"));
    }
    if pull.state == PullState::Draft {
        return detail.can.draft.then(|| {
            let ready = button(texts.pull_ready, &icons::GIT_PULL_REQUEST_ARROW).enabled(!busy);
            ready.kind(Kind::Main).build(look, |app: &mut App| app.act_on_pull(PullAct::Ready)).key("first")
        });
    }
    let merge = detail.merge.as_ref()?;
    if merge.auto.is_some() || merge.queued {
        let said = if merge.queued { texts.merge_is_queued } else { texts.merge_waits };
        return Some(badge(look, Tone::Info, said, false).key("first"));
    }
    if key(app).is_some_and(|it| app.merges.waiting((it.project, it.number)).is_some()) {
        return Some(badge(look, Tone::Info, texts.merge_is_queued, false).key("first"));
    }
    let way = way(app, merge)?;
    let passed = detail.checks.iter().all(|it| Stand::of(it).rank() == 3);
    let by_itself = !passed && merge.can_auto;
    let (armed, act) = if by_itself {
        (Armed::Auto, MergeAct::Auto(way))
    } else {
        (Armed::Merge, MergeAct::Merge { how: way, delete: false })
    };
    let asks = app.pull_armed(armed);
    let said = match (app.pulls.merging, by_itself) {
        (Some(MergeAct::Merge { .. }), _) => texts.merging,
        (Some(MergeAct::Auto(_)), _) => texts.merge_auto_starting,
        (_, true) if asks => texts.merge_auto_sure,
        (_, true) => texts.merge_auto,
        (_, false) if asks => texts.merge_sure,
        // How it is merged is said where there is room for it.
        (_, false) if wide >= 640.0 => way_words(way, look),
        (_, false) => texts.merge,
    };
    let glyph = if asks { &icons::CHECK } else { &icons::GIT_MERGE };
    // Merging over what is in the way is not what comes next.
    let clear =
        pull.review != Some(Reviewed::Refused) && !detail.checks.iter().any(|it| Stand::of(it).failed());
    let kind = if main && (clear || by_itself) { Kind::Main } else { Kind::Outline };
    let merge = button(said, glyph).kind(kind).enabled(!busy);
    let merge = merge.build(look, move |app: &mut App, tx: &mut Tx| {
        if app.arm_pull(armed, tx) {
            app.merge_on_page(act);
        }
    });
    Some(merge.key("first"))
}

/// Where the branch is worked on.
fn places(app: &App, pull: &Pull, look: &Look, words: bool, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let busy = app.pulls.starting.is_some();
    let said = if busy { texts.checking_out } else { texts.check_out };
    let face = if words { Button::new(said) } else { Button::new("").said(said) };
    let face = if busy {
        face.before(spinner(look, 14.0, look.theme.t.muted_foreground))
    } else {
        face.glyph(&icons::GIT_BRANCH).sign_size(14.0)
    };
    let face = face.after(&icons::CHEVRON_DOWN).help(texts.check_out_why).size(Size::Xs).enabled(!busy);
    let open = app.pulls.menus[PLACES].is_open();
    let item =
        |glyph, name: &'static str, why: &'static str, start| {
            MenuItem::new(name).key(name).lead(sign(look, glyph)).description(why).on_select_tx(
                move |app: &mut App, tx: &mut Tx| app.hand_pull_over(start, |_| String::new(), tx),
            )
        };
    let own = item(&icons::GIT_BRANCH, texts.check_out_apart, texts.check_out_apart_why, Start::Work);
    let here = item(&icons::FOLDER_GIT_2, texts.check_out_here, texts.check_out_here_why, Start::Here);
    let menu = Menu::new("pull-places")
        .label(texts.check_out)
        .trigger(face.on(open).face(look))
        .gutter(GAP)
        .placement(Placement::BottomEnd)
        .open_state(&app.pulls.menus[PLACES], |app: &mut App| &mut app.pulls.menus[PLACES]);
    let there = app.thread_on(&pull.branch).map(|id| {
        MenuItem::new(texts.open_thread)
            .key("thread")
            .lead(sign(look, &icons::MESSAGE_SQUARE))
            .on_select(move |app: &mut App| app.go_to(id))
    });
    let menu = there.into_iter().fold(menu, Menu::item);
    menu.item(own).item(here).build(&look.theme.kit, layer)
}

fn sign(look: &Look, glyph: &'static Icon) -> El {
    icon(glyph, 16.0).color(look.theme.t.muted_foreground).a11y_hidden()
}

fn more(app: &App, pull: &Pull, detail: Option<&PullDetail>, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let state = &app.pulls.menus[MORE];
    let face = Button::sign(&icons::ELLIPSIS, texts.pull_more).kind(Kind::GhostMuted).size(Size::Xs);
    let face = face.sign_size(16.0).on(state.is_open()).face(look);
    let item = |glyph, name: &'static str| MenuItem::new(name).key(name).lead(sign(look, glyph));
    let menu = Menu::new("pull-more")
        .label(texts.pull_more)
        .trigger(face)
        .gutter(GAP)
        .placement(Placement::BottomEnd)
        .open_state(state, |app: &mut App| &mut app.pulls.menus[MORE])
        .item(item(&icons::REFRESH_CW, texts.reload).on_select(App::refresh_pull));
    let menu = match detail {
        Some(detail) => {
            let menu = agent_items(app, menu, pull, detail, look, item);
            let menu = guide_item(app, look).into_iter().fold(menu, Menu::item);
            let menu = maintainers(app, menu, detail, look);
            let menu = merge_items(app, menu, pull, detail, look);
            facet_items(menu, look)
        }
        None => menu,
    };
    let (url, link, number) = (pull.url.clone(), pull.url.clone(), pull.number.to_string());
    let menu = menu
        .custom(rule(look))
        .item(
            MenuItem::new(super::open_on(&pull.url, look))
                .key("open")
                .lead(sign(look, &icons::ARROW_UP_RIGHT))
                .on_select_tx(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url))),
        )
        .item(item(&icons::LINK, texts.copy_link).on_select_tx(move |_: &mut App, tx| tx.copy(link.clone())))
        .item(
            item(&icons::HASH, texts.copy_pull_number)
                .on_select_tx(move |_: &mut App, tx| tx.copy(format!("#{number}"))),
        );
    let checkout = super::head::command(pull).map(|command| {
        let item = item(&icons::PROMPT, texts.copy_checkout).description(command.clone());
        item.on_select_tx(move |_: &mut App, tx| tx.copy(command.clone()))
    });
    let menu = checkout.into_iter().fold(menu, Menu::item);
    // That of the chat's own branch belongs to it anyway.
    let link = key(app).filter(|_| !is_own(app)).map(|key| {
        let (linked, name) = app.link_words(key, texts);
        let glyph = if linked { &icons::UNLINK_2 } else { &icons::LINK_2 };
        item(glyph, name).on_select_tx(move |app: &mut App, tx: &mut Tx| app.toggle_link(key, tx))
    });
    let menu = link.into_iter().fold(menu, Menu::item);
    let menu = match detail {
        Some(detail) => ending(app, menu, pull, detail, look),
        None => menu,
    };
    menu.build(&look.theme.kit, layer)
}

fn agent_items(
    app: &App,
    menu: Menu,
    pull: &Pull,
    detail: &PullDetail,
    look: &Look,
    item: impl Fn(&'static Icon, &'static str) -> MenuItem,
) -> Menu {
    let texts = look.texts;
    let hand = |it: MenuItem, start: Start, write: fn(&asks::About) -> String| {
        it.on_select_tx(move |app: &mut App, tx: &mut Tx| app.hand_pull_over(start, write, tx))
    };
    let ask =
        item(&icons::MESSAGE_CIRCLE_QUESTION_MARK, texts.ask_question).description(texts.ask_question_why);
    let explain = item(&icons::BOOK_OPEN, texts.explain_pull).description(texts.explain_pull_why);
    let menu =
        menu.item(hand(ask, Start::Ask, asks::question)).item(hand(explain, Start::Ask, asks::explain));
    if !waits_for_all(pull) || !asks::has_findings(detail) {
        return menu;
    }
    let fix = if app.pull_beside_chat() { texts.fix_findings_here } else { texts.fix_findings };
    menu.item(hand(item(&icons::HAMMER, fix), Start::Work, asks::findings))
}

fn guide_item(app: &App, look: &Look) -> Option<MenuItem> {
    let texts = look.texts;
    let running = app.is_guiding();
    let there = app.guide_now().is_some_and(|it| it.guide.is_some());
    let name = match there {
        _ if running => texts.guide_is_written,
        true => texts.rewrite_guide,
        false => texts.write_guide,
    };
    let item = MenuItem::new(name).key("guide").lead(sign(look, &icons::SCROLL_TEXT)).disabled(running);
    app.guides_on().then(|| item.on_select(App::write_guide))
}

/// What a second press confirms.
fn sure(app: &App, item: MenuItem, armed: Armed, act: impl Fn(&mut App) + 'static) -> MenuItem {
    // The menu stays for the second press.
    item.close_on_select(app.pull_armed(armed)).on_select_tx(move |app: &mut App, tx: &mut Tx| {
        if app.arm_pull(armed, tx) {
            act(app);
        }
    })
}

fn merge_items(app: &App, menu: Menu, pull: &Pull, detail: &PullDetail, look: &Look) -> Menu {
    let texts = look.texts;
    if !waits_for_all(pull) {
        return menu;
    }
    let mut items = Vec::new();
    if detail.can.draft {
        let (name, glyph, act) = if pull.state == PullState::Draft {
            (texts.pull_ready, &icons::GIT_PULL_REQUEST_ARROW, PullAct::Ready)
        } else {
            (texts.to_draft, &icons::GIT_PULL_REQUEST_DRAFT, PullAct::Draft)
        };
        let item = MenuItem::new(name).key("draft").lead(sign(look, glyph));
        items.push(item.on_select(move |app: &mut App| app.act_on_pull(act.clone())));
    }
    let merge = detail.merge.as_deref().filter(|it| it.state != MergeState::Conflicts);
    if let Some((merge, how)) = merge.and_then(|it| Some((it, way(app, it)?))) {
        if pull.state == PullState::Open {
            let name = if app.pull_armed(Armed::MergeNow) { texts.merge_sure } else { texts.merge_now };
            let item = MenuItem::new(name).key("merge-now").lead(sign(look, &icons::GIT_MERGE));
            items.push(sure(app, item, Armed::MergeNow, move |app| {
                app.merge_on_page(MergeAct::Merge { how, delete: false });
            }));
        }
        items.extend(key(app).filter(|_| pull.state == PullState::Open).map(|key| {
            let of = (key.project, key.number);
            if app.merges.waiting(of).is_some() {
                let out = MenuItem::new(texts.queue_take_out).key("queue").lead(sign(look, &icons::X));
                return out.on_select(move |app: &mut App| {
                    app.act_on_queue(of.0, QueueAct::Remove { number: of.1 });
                });
            }
            let add = MenuItem::new(texts.queue_add).key("queue").lead(sign(look, &icons::LIST_END));
            let add = add.description(texts.queue_add_why);
            add.on_select(move |app: &mut App| {
                let known = app.pulls.known().cloned();
                let done = known.map(|it| app.enqueue(of, &it, Some(how)));
                app.problem = done.and_then(Result::err).or(app.problem.take());
            })
        }));
        let clock = |name: &'static str| MenuItem::new(name).key("auto").lead(sign(look, &icons::CLOCK));
        if merge.auto.is_some() {
            let stop = clock(texts.merge_auto_off);
            items.push(stop.on_select(|app: &mut App| app.merge_on_page(MergeAct::StopAuto)));
        } else if merge.can_auto {
            let armed = app.pull_armed(Armed::AutoNow);
            let item = clock(if armed { texts.merge_auto_sure } else { texts.merge_auto });
            items.push(sure(app, item, Armed::AutoNow, move |app| app.merge_on_page(MergeAct::Auto(how))));
        }
    }
    let menu = if items.is_empty() { menu } else { menu.custom(rule(look)) };
    let menu = items.into_iter().fold(menu, Menu::item);
    let Some(merge) = merge.filter(|it| it.ways.len() > 1) else { return menu };
    let chosen = way(app, merge);
    merge.ways.iter().fold(menu.custom(rule(look)), |menu, way| {
        let way = *way;
        let item = MenuItem::new(way_words(way, look)).key(format!("way-{way:?}")).radio(chosen == Some(way));
        menu.item(item.close_on_select(false).on_select(move |app: &mut App| {
            (app.pulls.way, app.last_merge) = (Some(way), Some(way));
        }))
    })
}

/// Whether those of the repository may push to its branch.
fn maintainers(app: &App, menu: Menu, detail: &PullDetail, look: &Look) -> Menu {
    let Some(may) = detail.can.maintainers else { return menu };
    let item = MenuItem::new(look.texts.maintainers_may)
        .key("maintainers")
        .description(look.texts.maintainers_may_why);
    let item = item.checked(may).disabled(app.pulls.acting.is_some()).close_on_select(false);
    menu.custom(rule(look))
        .item(item.on_select(move |app: &mut App| app.act_on_pull(PullAct::Maintainers { may: !may })))
}

/// Who it is assigned to and its milestone are only seen on the page once there are any.
fn facet_items(menu: Menu, look: &Look) -> Menu {
    let texts = look.texts;
    let item = |name: &str, key: &str, glyph, facet| {
        MenuItem::new(texts.facet_change.replacen("{}", name, 1))
            .key(key.to_owned())
            .lead(sign(look, glyph))
            .on_select(move |app: &mut App| app.choose_facet(On::Pull, facet))
    };
    menu.custom(rule(look))
        .item(item(texts.facet_assignees, "assignees", &icons::USER_CHECK, PullFacet::Assignees))
        .item(item(texts.facet_milestone, "milestone", &icons::MILESTONE, PullFacet::Milestone))
}

/// Closing it, opening it again, or what is left to do after its end.
fn ending(app: &App, menu: Menu, pull: &Pull, detail: &PullDetail, look: &Look) -> Menu {
    let texts = look.texts;
    let item = |name: &'static str, key: &str, glyph: &'static Icon, bad: bool| {
        let t = &look.theme.t;
        let color = if bad { t.destructive } else { t.muted_foreground };
        MenuItem::new(name).key(key.to_owned()).lead(icon(glyph, 16.0).color(color).a11y_hidden()).danger(bad)
    };
    let mut items = Vec::new();
    if detail.can.close && waits_for_all(pull) {
        let name = if app.pull_armed(Armed::Close) { texts.close_sure } else { texts.close_pull };
        let close = item(name, "close", &icons::GIT_PULL_REQUEST_CLOSED, true);
        items.push(sure(app, close, Armed::Close, |app| {
            app.act_on_pull(PullAct::Close { body: String::new() });
        }));
    }
    if detail.can.reopen && pull.state == PullState::Closed {
        let reopen = item(texts.reopen_pull, "reopen", &icons::GIT_PULL_REQUEST_ARROW, false);
        items.push(reopen.on_select(|app: &mut App| {
            app.act_on_pull(PullAct::Reopen { body: String::new() });
        }));
    }
    if detail.can.revert && pull.state == PullState::Merged {
        let armed = app.pull_armed(Armed::Revert);
        let name = if armed { texts.revert_sure } else { texts.revert_pull };
        let revert = item(name, "revert", &icons::ROTATE_CCW, armed);
        items.push(sure(app, revert, Armed::Revert, |app| app.act_on_pull(PullAct::Revert)));
    }
    if detail.can.delete_branch && !waits_for_all(pull) {
        let name = if app.pull_armed(Armed::Branch) { texts.delete_branch_sure } else { texts.delete_branch };
        let why = texts.delete_branch_why.replacen("{}", &pull.branch, 1);
        let delete = item(name, "delete-branch", &icons::TRASH_2, true).description(why);
        items.push(sure(app, delete, Armed::Branch, |app| app.act_on_pull(PullAct::DeleteBranch)));
    }
    let menu = if items.is_empty() { menu } else { menu.custom(rule(look)) };
    items.into_iter().fold(menu, Menu::item)
}
