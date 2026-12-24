//! The page about the agents: all accounts in a list, everything about one of them beside it, and how the daemon looks
//! after their programs. The measures are those of DevBench, see THIRD_PARTY_NOTICES.md.

mod adding;
mod coloring;
mod custom;
mod detail;
mod models;
pub mod quotas;
pub mod sessions;
mod setup;
mod update;
mod variables;

use crucible_kit::{Button, Kind, Look, Size, spinner};
use crucible_proto::{Account, ProjectId, Upkeep};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, ScrollSpec, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{ControlSize, Switch};

pub use adding::dialogs;
pub use quotas::Asked as AskedQuotas;

use super::lines::{heading, held, line_with, put_back, rule};
use super::seconds::Seconds;
use super::{group, scope, setting};
use crate::agents::{chosen, listed, same_login};
use crate::app::App;
use crate::{emblem, overview};

/// Below this much room the list stands alone and each account has a page of its own.
const BESIDE: f32 = 720.0;
/// How wide the list is beside the details.
const LIST: f32 = 272.0;
/// How high both are then, as far as the window has room.
const HIGH: (f32, f32) = (512.0, 704.0);
/// What the window needs above and below them.
const AROUND: f32 = 176.0;
const VERSION: TextStyle = TextStyle { size: 12.0, line_height: 16.0, ..font::CODE };

/// `room` is how wide the rows are, and `high` how high the window is.
pub fn page(app: &App, look: &Look, room: f32, high: f32, layer: &mut Vec<El>) -> Vec<El> {
    // Only whether an account is used can differ from project to project.
    let free = look;
    let look = &Look { fixed: app.scope().map(|_| look.texts.set_for_all), ..look.clone() };
    let upkeep = app.agents.care.upkeep.map(|it| upkeep(app, it, look, layer));
    if room < BESIDE
        && app.agents.step
        && let Some(account) = chosen(app)
    {
        let details = detail::all(app, account, look, layer);
        return vec![col().key("detail").w_full().pb(32.0).gap(24.0).children(details)];
    }
    let card = card(app, look, room, high, layer);
    let providers = col().key("providers").w_full().pb(32.0).gap(4.0).child(head(app, look)).child(card);
    let generators = super::generators::group(app, look, layer);
    let first = [scope::sentence(app, free, layer), providers];
    first.into_iter().chain(generators).chain(upkeep).chain([quotas::group(app, look)]).collect()
}

fn head(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let title = heading(look, texts.providers);
    let add = Button::sign(&icons::PLUS, texts.add_provider)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, App::choose_provider)
        .key("add");
    let named = row().key("named").gap(4.0).center_y().child(title).child(held(look, add));
    row()
        .key("head")
        .w_full()
        .min_h(28.0)
        .pl(16.0)
        .pr(8.0)
        .gap(8.0)
        .center_y()
        .child(named)
        .child(rule(look))
        .child(checked(app, look))
}

/// When the programs were looked at last. A press does it again.
fn checked(app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let busy = app.agents.checking;
    let words =
        |it: &str, style| text(it.to_owned()).font(style).color(t.muted_foreground).group_color(t.foreground);
    let said = match (busy, app.agents.care.checked) {
        (true, _) => vec![words(texts.checking_providers, font::SMALL_MEDIUM)],
        (_, None) => vec![words(texts.check_again, font::SMALL_MEDIUM)],
        (_, Some(at)) => {
            let ago = overview::ago(at, app.now, texts);
            // Only what counts up has letters of one width.
            let word = |it: &str| {
                let counts = it.contains(|it: char| it.is_ascii_digit());
                words(it, if counts { TextStyle { weight: 500.0, ..VERSION } } else { font::SMALL_MEDIUM })
            };
            std::iter::once(texts.checked).chain(ago.split(' ')).map(word).collect()
        }
    };
    let said = said.into_iter().enumerate().map(|(at, it)| it.key(format!("word-{at}")));
    let sign = if busy {
        spinner(look, 14.0, t.muted_foreground)
    } else {
        icon(&icons::REFRESH_CW, 14.0).color(t.muted_foreground)
    };
    let sign = sign.key("sign").a11y_hidden();
    let button = row()
        .key("check")
        .h(24.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(6.0)
        .role("button")
        .label(texts.check_providers)
        .help(texts.check_providers)
        .hover_group()
        .child(sign)
        .child(row().key("said").gap(4.0).center_y().children(said));
    if busy {
        return button.disabled(true);
    }
    button.hover(t.accent).cursor(Cursor::Pointer).focusable(true).focus_ring(2.0, 0.0, look.focus).on_press(
        |app: &mut App| {
            app.check_accounts();
            app.ask_care(true);
        },
    )
}

/// The list and the details of the chosen one.
fn card(app: &App, look: &Look, room: f32, high: f32, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let beside = room >= BESIDE;
    let chosen = chosen(app);
    let line = || el().w_full().h(1.0).fill(t.border.alpha(t.border.a * 0.5)).a11y_hidden();
    let entries = listed(app).into_iter().flat_map(|it| {
        let on = beside && chosen.is_some_and(|chosen| chosen.id == it.id);
        let entry = entry(app, it, on, look, layer);
        // It leads to a page of its own then.
        let leads = (!beside)
            .then(|| icon(&icons::CHEVRON_RIGHT, 14.0).key("leads").color(t.muted_foreground).a11y_hidden());
        [entry.children(leads), line().key(format!("line-{}", it.id))]
    });
    let entries: Vec<_> = entries.collect();
    let faint = t.muted_foreground;
    let add = row()
        .key("add")
        .w_full()
        .h(44.0)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .hover_group()
        .hover(t.muted.alpha(t.muted.a * 0.25))
        .role("button")
        .label(texts.add_provider)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(icon(&icons::PLUS, size::ICON).color(faint).group_color(t.foreground).a11y_hidden())
        .child(text(texts.add_provider).font(font::UI).color(faint).group_color(t.foreground))
        .on_press(App::choose_provider);
    let add = if look.fixed.is_some() { held(look, add) } else { add };
    let list = col().key("all").w_full().role("list").label(texts.providers).children(entries).child(add);
    if !beside {
        return col().key("both").w_full().child(col().key("list").w_full().child(list));
    }
    let details = match chosen {
        Some(it) => detail::all(app, it, look, layer),
        None => {
            let words = text(texts.no_providers_yet).font(font::UI).color(t.muted_foreground).wrap();
            vec![row().key("none").w_full().px(24.0).py(8.0).child(words)]
        }
    };
    // Another account begins at its top.
    let about = chosen.map_or_else(String::new, |it| it.id.clone());
    let details = col().key(about).w_full().py(16.0).gap(24.0).children(details);
    let edge = t.border.alpha(t.border.a * 0.6);
    let scrolled =
        |it: El| col().h_full().min_h(0.0).scroll(ScrollSpec::default()).scroll_edge_fade(24.0).child(it);
    let list = scrolled(list).key("list").w(LIST).border_sides([0.0, 1.0, 0.0, 0.0], edge);
    // With the keyboard one may come to what is below the window: only the list it is in scrolls by itself.
    let about = scrolled(details).key("detail").w(0.0).grow(1.0).on_focus_within_change(
        |_: &mut App, within, tx: &mut Tx| {
            if within && tx.focus_visible() {
                tx.scroll_into_view("both");
            }
        },
    );
    row().key("both").w_full().h((high - AROUND).clamp(HIGH.0, HIGH.1)).child(list).child(about)
}

/// How an account is doing.
struct State {
    said: String,
    more: Option<String>,
    /// Of the point before it, where something is wrong.
    ink: Option<Color>,
}

fn state(app: &App, account: &Account, look: &Look) -> State {
    let (t, texts) = (&look.theme.t, look.texts);
    let (red, yellow) = (Some(t.destructive), Some(t.warning));
    let is = |said: &str, more: Option<&str>, ink| State {
        said: said.to_owned(),
        more: more.map(str::to_owned),
        ink,
    };
    match account.problem.as_deref() {
        _ if account.off_in(app.scope()) => is(texts.account_off, None, None),
        _ if account.missing => is(texts.program_not_found, Some(texts.program_missing_detail), red),
        Some(_) if account.signed_out => is(texts.signed_out, None, red),
        Some(problem) => is(texts.account_troubled, Some(problem), yellow),
        None if account.same_as.is_some() => is(&same_login(app, account, look), None, yellow),
        None if account.endpoint.is_some() => {
            let host = account.endpoint.as_deref().unwrap_or_default();
            is(&format!("{} · {} ({host})", texts.authenticated, texts.own_endpoint), None, None)
        }
        None => match &account.plan {
            Some(plan) => is(&format!("{} · {plan}", texts.authenticated), None, None),
            None if account.signs_in => is(texts.authenticated, None, None),
            None => is(texts.account_there, None, None),
        },
    }
}

fn dot(ink: Color) -> El {
    el().key("dot").size(6.0, 6.0).radius(3.0).fill(ink).a11y_hidden()
}

fn version(account: &Account, look: &Look) -> Option<El> {
    let said = account.version.as_ref().filter(|_| !account.missing)?;
    let numbered = said.starts_with(|it: char| it.is_ascii_digit());
    let said = if numbered { format!("v{said}") } else { said.clone() };
    Some(text(said).key("version").font(VERSION).color(look.theme.t.muted_foreground).truncate())
}

/// That a project says something else, and the way back.
fn origin(app: &App, account: &Account, project: ProjectId, look: &Look, layer: &mut Vec<El>) -> El {
    /// Each needs one of its own to be open alone. Nobody has more accounts.
    const KEYS: [&str; 12] = [
        "used-0", "used-1", "used-2", "used-3", "used-4", "used-5", "used-6", "used-7", "used-8", "used-9",
        "used-10", "used-11",
    ];
    // The row is changed here, whatever else is fixed.
    let look = &Look { fixed: None, ..look.clone() };
    let said = |on: bool| if on { look.texts.on } else { look.texts.off }.to_owned();
    let at = listed(app).iter().position(|it| it.id == account.id);
    let sign = at.and_then(|it| KEYS.get(it)).map(|key| scope::Origin {
        key,
        own: Some(said(!account.off_in(Some(project)))),
        all: Some(said(!account.off())),
        usual: said(true),
        others: Vec::new(),
        clear: |_| {},
    });
    let sign = sign.map(|it| it.sign(app, look, layer));
    let id = account.id.clone();
    let back = move |app: &mut App, _: &mut Tx| app.switch_account_in(project, &id, None);
    row().key("signs").center_y().children(sign).child(put_back(look, back))
}

/// One account in the list.
fn entry(app: &App, account: &Account, chosen: bool, look: &Look, layer: &mut Vec<El>) -> El {
    /// The lines of its state.
    const STATE: TextStyle = TextStyle { line_height: 18.0, ..font::SMALL };
    let t = &look.theme.t;
    let (state, id) = (state(app, account, look), account.id.clone());
    let running = crate::agents::care::install(app, account).and_then(|it| it.running.clone());
    let (said, ink) = match running {
        Some(it) if it.is_empty() => (look.texts.is_updating.to_owned(), None),
        Some(it) => (format!("{} · {it}", look.texts.is_updating), None),
        None => {
            let more = state.more.filter(|_| state.ink.is_some());
            let said = more.map_or_else(|| state.said.clone(), |it| format!("{} · {it}", state.said));
            (said, state.ink)
        }
    };
    let words = text(said.clone())
        .key("state")
        .font(STATE)
        .color(t.muted_foreground.alpha(t.muted_foreground.a * 0.8))
        .wrap()
        .wrap_anywhere()
        .max_lines(2)
        .shrink();
    let dot = ink.map(|it| row().key("dot-place").h(18.0).center_y().child(dot(it)));
    let name = text(account.name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate();
    let named = row()
        .key("named")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(name.shrink())
        .children(version(account, look).map(|it| it.max_w(96.0)))
        .children(update::sign(app, account, true, look, layer));
    let about = col()
        .key("about")
        .grow(1.0)
        .w(0.0)
        .gap(2.0)
        .child(named)
        .child(row().key("states").w_full().gap(6.0).items_start().children(dot).child(words));
    let sign = row().key("sign").size(20.0, 20.0).center();
    let sign = sign.child(emblem::named_sign(account, t.card, look, size::ICON));
    let left = row().key("left").grow(1.0).w(0.0).gap(12.0).items_start().child(sign).child(about);
    let off = account.off_in(app.scope());
    let left = if off && !chosen { left.group_opacity(0.6, 1.0) } else { left };
    let switch = account.setup.as_deref().map(|setup| {
        let id = account.id.clone();
        let project = app.scope();
        let switch = Switch::new(!off)
            .key("on")
            .label(look.texts.account_on.replacen("{}", &account.name, 1))
            .hide_label()
            .control_size(ControlSize::Regular)
            .on_toggle(move |app: &mut App| match project {
                Some(project) => app.switch_account_in(project, &id, Some(off)),
                None => app.switch_account(&id),
            })
            .build(&look.theme.kit)
            .min_h(size::TARGET)
            .center_y();
        let own = project.filter(|it| setup.projects.contains_key(it));
        let signs = own.map(|project| origin(app, account, project, look, layer));
        row().key("used").gap(4.0).center_y().children(signs).child(switch)
    });
    let line = row()
        .key(account.id.clone())
        .w_full()
        .min_h(56.0)
        .px(16.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .hover_group()
        .role("button")
        .label(format!("{}, {said}", account.name))
        .a11y_selected(chosen)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .on_press(move |app: &mut App| app.list_account(&id))
        .child(left)
        .children(switch);
    if chosen { line.fill(t.foreground.alpha(0.06)) } else { line.hover(t.muted.alpha(t.muted.a * 0.25)) }
}

/// How the daemon looks after the programs by itself.
fn upkeep(app: &App, now: Upkeep, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, usual) = (look.texts, Upkeep::default());
    let reset = (now.every != usual.every)
        .then(|| put_back(look, move |app, _| app.set_upkeep(|it| it.every = usual.every)));
    let field = Seconds {
        name: texts.checks_every,
        now: now.every,
        step: 30,
        typed: &app.agents.care.every,
        place: |app| &mut app.agents.care.every,
        set: |app, it| app.set_upkeep(|now| now.every = it),
    };
    let field = field.build(look);
    let every = line_with(look, texts.checks_every, Some(texts.checks_every_detail), reset)
        .key("every")
        .child(held(look, field));
    let updates = setting(
        look,
        "updates",
        texts.checks_updates,
        Some(texts.checks_updates_detail),
        &[texts.off, texts.on],
        (Some(now.updates.into()), Some(usual.updates.into())),
        |app, at, _: &mut Tx| {
            app.set_upkeep(|it| it.updates = at == 1);
            app.ask_care(false);
        },
    );
    let installs = setting(
        look,
        "installs",
        texts.auto_update,
        Some(texts.auto_update_detail),
        &[texts.off, texts.on],
        (Some(now.installs.into()), Some(usual.installs.into())),
        |app, at, _: &mut Tx| app.set_upkeep(|it| it.installs = at == 1),
    );
    group(
        look,
        "upkeep",
        Some(texts.advanced),
        vec![installs, every, updates, super::compact::row_of(app, look, layer)],
    )
}
