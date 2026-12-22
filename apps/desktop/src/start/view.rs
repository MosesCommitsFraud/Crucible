//! How the first page looks. Its measures and words are those of DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size, spinner};
use crucible_proto::Account;
use crucible_theme::{font, icons};
use rune::{El, ScrollSpec, Span, TextStyle, Tx, col, el, icon, row, spacer, text};

use super::projects;
use crate::agents::{care, guide};
use crate::app::App;
use crate::emblem;
use crate::settings::Page;

const WIDTH: f32 = 768.0;
/// From how wide a window on the names of the parts stand beside them.
const WIDE: f32 = 640.0;
/// What stands before a row, and what is between that and its words.
pub const LEAD: f32 = 20.0;
pub const GAP: f32 = 12.0;
const TITLE: TextStyle = TextStyle { tracking: -0.6, ..TextStyle::new(24.0, 600.0).lh(32.0) };
/// So many logos hint at what can be added.
const HINTS: usize = 6;

/// `width` is how wide the window is.
pub fn page(app: &App, look: &Look, width: f32) -> El {
    let (t, texts, wide) = (&look.theme.t, look.texts, width >= WIDE);
    let machine = &app.here;
    let (before, after) = texts.setting_up.split_once("{}").unwrap_or((texts.setting_up, ""));
    let named = Span::new(before.len(), before.len() + machine.len()).color(t.foreground);
    let about = text(format!("{before}{machine}{after}")).key("about").font(font::UI).spans(vec![named]);
    let rule = t.border.alpha(t.border.a * 0.6);
    let agents = agents(app, look, machine, wide);
    let parts =
        [("agents", texts.agents, Some(agents)), ("projects", texts.projects, projects::part(app, look))];
    let parts = parts.into_iter().filter_map(|(key, name, rows)| Some((key, name, rows?)));
    let parts = parts.map(|(key, name, rows)| {
        let name = text(name).font(font::UI.lh(40.0)).color(t.muted_foreground);
        let name = if wide { name.w(96.0) } else { name };
        let part = if wide { row().gap(40.0) } else { col() };
        let rows = if wide { rows.grow(1.0).min_w(0.0) } else { rows.w_full() };
        let part = part.key(key).w_full().py(16.0).child(name.key("name")).child(rows.key("rows"));
        col().key(format!("part-{key}")).w_full().child(part).child(el().w_full().h(1.0).fill(rule))
    });
    let body = col()
        .key("start")
        .w_full()
        .max_w(WIDTH)
        .shrink()
        .px(24.0)
        .pt(if wide { 80.0 } else { 48.0 } - look.bar)
        .pb(32.0)
        .child(text(texts.welcome).key("title").font(TITLE).color(t.foreground).wrap())
        .child(about.color(t.muted_foreground).wrap().mt(6.0))
        .child(el().key("rule").w_full().h(1.0).mt(40.0).fill(rule))
        .children(parts)
        .child(buttons(app, look));
    col()
        .key("main")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(row().key("page").w_full().justify_center().child(body))
}

/// What the page ends with.
fn buttons(app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let busy = app.start.bringing.is_some();
    let chosen = app.chosen_projects();
    let new = chosen.iter().filter(|it| !app.is_project(it)).count();
    let ready = app.accounts.iter().any(|it| state(it) == State::Ready);
    let name = match (busy, new) {
        (true, _) if chosen.is_empty() => texts.starting_now.to_owned(),
        (true, _) => texts.importing.to_owned(),
        (_, 0) if chosen.is_empty() => texts.start_now.to_owned(),
        (_, 0) => texts.import_threads_and_start.to_owned(),
        (_, new) => (texts.import_and_start)(new),
    };
    let start = Button::new(&name).kind(Kind::Main).enabled(ready && !busy).build(look, App::begin);
    let without = Button::new(texts.start_without_agent).kind(Kind::GhostMuted).enabled(!busy);
    let without = (!ready).then(|| without.build(look, App::begin).key("without"));
    let need = text(texts.need_an_agent).font(font::SMALL).color(t.muted_foreground);
    row()
        .key("buttons")
        .w_full()
        .mt(24.0)
        .gap(GAP)
        .flex_wrap()
        .center_y()
        .children(without)
        .child(spacer())
        .children((!ready).then_some(need))
        .child(start.key("start"))
}

/// A picture in the column that all rows share.
pub fn lead(picture: El) -> El {
    row().size(LEAD, LEAD).center().child(picture)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum State {
    Ready,
    SignIn,
    Troubled,
    Missing,
    Off,
}

fn state(account: &Account) -> State {
    match &account.problem {
        _ if account.off() => State::Off,
        _ if account.missing => State::Missing,
        Some(_) if account.signed_out => State::SignIn,
        Some(_) => State::Troubled,
        None => State::Ready,
    }
}

/// Those that are there, and below them those that could be.
fn agents(app: &App, look: &Look, machine: &str, wide: bool) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let mut known: Vec<_> = app.accounts.iter().map(|it| (state(it), it)).collect();
    known.sort_by_cached_key(|(state, it)| (*state, it.name.to_lowercase()));
    let (there, others): (Vec<_>, Vec<_>) = known.into_iter().partition(|it| it.0 < State::Missing);
    let checking = (there.is_empty() && (app.accounts.is_empty() || app.agents.checking)).then(|| {
        let said = texts.checking_machine.replace("{}", machine);
        text(said).key("checking").font(font::UI.lh(40.0)).color(t.muted_foreground)
    });
    let open = app.start.more.unwrap_or(there.is_empty() && checking.is_none());
    let (name, ink) = match there.is_empty() {
        true => (texts.set_up_agent, t.foreground),
        false => (texts.add_more_agents, t.muted_foreground),
    };
    let hints = others.iter().take(if open { 0 } else { HINTS });
    let hints = hints.map(|(_, it)| emblem::agent_grey(&it.provider, t.foreground, 14.0).key(it.id.clone()));
    let hints = row().key("hints").gap(8.0).center_y().opacity(0.6).children(hints).a11y_hidden();
    let turned = if open { &icons::CHEVRON_UP } else { &icons::CHEVRON_DOWN };
    let more = row()
        .key("more")
        .w_full()
        .min_h(40.0)
        .gap(GAP)
        .center_y()
        .radius(6.0)
        .role("button")
        .focusable(true)
        .label(name)
        .expanded(open)
        .on_press(move |app: &mut App| app.start.more = Some(!open))
        .child(lead(icon(&icons::PLUS, 16.0).color(t.muted_foreground).a11y_hidden()))
        .child(text(name).font(font::UI).color(ink))
        .child(hints)
        .child(spacer())
        .child(icon(turned, 16.0).color(t.muted_foreground).a11y_hidden());
    let more = (!others.is_empty()).then_some(more);
    let grid = (open && !others.is_empty()).then(|| {
        let columns = if wide { 2 } else { 1 };
        let rows = others.chunks(columns).map(|pair| {
            let cells = pair.iter().map(|(state, it)| agent(app, it, *state, true, look).grow(1.0).w(0.0));
            let rest = (pair.len() < columns).then(|| el().grow(1.0).w(0.0));
            row().key(pair[0].1.id.clone()).w_full().gap(32.0).children(cells).children(rest)
        });
        col().key("others").w_full().children(rows).child(registry(app, look))
    });
    let there = there.into_iter().map(|(state, it)| agent(app, it, state, false, look));
    col().children(there).children(checking).children(more).children(grid)
}

/// The way to agents that Crucible does not know by itself.
fn registry(app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let about = format!("{}: {}", texts.browse, texts.more_in_registry);
    let browse = Button::new(texts.browse).said(&about);
    let browse = browse.kind(Kind::Outline).size(Size::Xs).enabled(app.link.is_some());
    let said = text(texts.more_in_registry).key("said").font(font::UI).color(t.muted_foreground);
    row()
        .key("registry")
        .w_full()
        .min_h(36.0)
        .gap(GAP)
        .center_y()
        .child(lead(icon(&icons::TERMINAL_2, 16.0).color(t.muted_foreground).a11y_hidden()))
        .child(said.wrap().w(0.0).grow(1.0))
        .child(browse.build(look, App::browse_registry).key("act"))
}

/// An agent with what can be done about it. `small` is one that could be added.
fn agent(app: &App, account: &Account, state: State, small: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let act = act(app, account, state, look);
    let about = match state {
        State::Missing if act.is_none() => Some(texts.not_installed),
        State::SignIn if !small => Some(texts.signed_out),
        State::Troubled if !small => account.problem.as_deref(),
        _ => None,
    };
    let about = about.map(|it| {
        let about = text(it.to_owned()).key("about").font(font::SMALL.lh(19.5)).color(t.muted_foreground);
        about.wrap().wrap_anywhere().max_lines(2)
    });
    let ready = || {
        row()
            .key("ready")
            .gap(6.0)
            .center_y()
            .child(icon(&icons::CHECK, 14.0).color(t.success_foreground).a11y_hidden())
            .child(text(texts.ready).font(font::SMALL_MEDIUM).color(t.success_foreground))
    };
    let name = if small { font::UI } else { font::UI_MEDIUM };
    let name = text(account.name.clone()).key("name").font(name).color(t.foreground).truncate();
    let sign = emblem::agent_in(&account.provider, t.muted_foreground, if small { 16.0 } else { 18.0 });
    row()
        .key(account.id.clone())
        .w_full()
        .min_h(if small { 36.0 } else { 40.0 })
        .py(if small { 0.0 } else { 4.0 })
        .gap(GAP)
        .center_y()
        .child(lead(sign))
        .child(col().key("said").grow(1.0).w(0.0).child(name).children(about))
        .children((state == State::Ready).then(ready))
        .children(act)
}

/// The one step that brings an agent further.
fn act(app: &App, account: &Account, state: State, look: &Look) -> Option<El> {
    let (t, texts, id) = (&look.theme.t, look.texts, account.id.clone());
    let small = |name| Button::new(name).kind(Kind::Outline).size(Size::Xs);
    let named = |name: &str| format!("{name}: {}", account.name);
    let details = |name| {
        let id = id.clone();
        let open = move |app: &mut App| {
            app.show_page(Page::Agents);
            app.list_account(&id);
        };
        small(name).said(&named(name)).build(look, open)
    };
    let button = match state {
        State::Ready => return None,
        State::Off => {
            let on = move |app: &mut App| app.switch_account(&id);
            small(texts.turn_on).said(&named(texts.turn_on)).enabled(app.link.is_some()).build(look, on)
        }
        State::SignIn if account.signs_in => {
            let said = named(texts.sign_in);
            let sign = small(texts.sign_in).said(&said).glyph(&icons::PROMPT);
            sign.enabled(app.link.is_some())
                .build(look, move |app: &mut App, tx: &mut Tx| app.start_signing(&id, tx))
        }
        State::SignIn | State::Troubled => details(texts.details),
        State::Missing => {
            let said = named(texts.install);
            match care::install(app, account) {
                Some(it) if it.running.is_some() => {
                    let wait = small(texts.is_installing).before(spinner(look, 14.0, t.muted_foreground));
                    wait.enabled(false).build(look, |_: &mut App| {})
                }
                Some(it) if it.runs => {
                    let provider = it.provider.clone();
                    let ask = move |app: &mut App| app.agents.care.asking = Some(provider.clone());
                    let install = small(texts.install).said(&said).glyph(&icons::PROMPT);
                    install.enabled(app.link.is_some()).build(look, ask)
                }
                _ => {
                    let guide = guide(&account.provider)?;
                    let open = small(texts.install).said(&said).glyph(&icons::EXTERNAL_LINK);
                    open.help(guide).build(look, move |_: &mut App, tx: &mut Tx| drop(tx.open_url(guide)))
                }
            }
        }
    };
    Some(button.key("act"))
}
