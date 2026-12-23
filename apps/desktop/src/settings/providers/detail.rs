//! Everything about one account: how it is doing, how its program is started, its models and what it brings along.

use crucible_kit::{Button, Kind, Look, Size, ground};
use crucible_proto::{Account, AccountSetup};
use crucible_theme::{font, icons, size};
use rune::{El, LiveRegion, TextStyle, Tx, col, row, text};
use rune_kit::TextInput;

use super::super::lines::{held, line, line_with, put_back, ruled};
use super::super::veil::veiled;
use super::{coloring, dot, models, sessions, setup, state, update, variables, version};
use crate::agents::care::{self, Part, fields};
use crate::agents::{extensions, tasks};
use crate::app::App;
use crate::emblem;
use crate::usage::{access, provider_name};

/// Of the fields beside the names.
const FIELD: f32 = 224.0;

pub fn all(app: &App, account: &Account, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let about = [status(app, account, look), name(app, account, look, layer)];
    let about = about.into_iter().chain(access(app, account, look)).collect();
    let title = |it: &str| {
        let words = text(it.to_owned()).key("title").font(font::SECTION).color(look.theme.t.foreground);
        row().key("head").w_full().min_h(28.0).px(16.0).center_y().child(words.wrap())
    };
    let head = head(app, account, look, layer);
    let mut all = vec![section(look, "about", head, about)];
    all.push(section(look, "login", title(texts.set_up_login), setup::rows(app, account, look)));
    if account.setup.is_some() {
        all.push(section(look, "runtime", title(texts.runtime), runtime(app, account, look, layer)));
        all.push(variables::section(app, account, look, title(texts.environment), layer));
    }
    all.push(models::section(app, account, look, title(texts.models), layer));
    let servers = extensions::servers(app, account, look);
    all.push(section(look, "servers", title(texts.mcp_servers), servers));
    all.push(section(look, "skills", title(texts.skills), extensions::skills(app, account, look)));
    all.push(section(look, "plugins", title(texts.plugins), extensions::plugins(app, account, look)));
    let sessions = sessions::rows(app, account, look, layer);
    all.extend(sessions.map(|it| section(look, "sessions", title(texts.own_sessions), it)));
    let limit = tasks(app, account, look);
    all.extend(limit.map(|it| section(look, "tasks", title(texts.tasks), vec![it])));
    all
}

/// Rows that belong together, without a card of their own.
pub fn section(look: &Look, key: &str, head: El, rows: Vec<El>) -> El {
    let rows = col().key("rows").w_full().padding(1.0).children(ruled(look, rows));
    col().key(key.to_owned()).w_full().gap(10.0).child(head).child(rows)
}

fn head(app: &App, account: &Account, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let sign = row().key("sign").size(20.0, 20.0).center();
    let sign = sign.child(emblem::named_sign(account, t.card, look, size::ICON));
    let name = text(account.name.clone()).key("title").font(font::SECTION).color(t.foreground).truncate();
    let id = account.id.clone();
    let changed = account.setup.as_deref().is_some_and(|it| {
        let off = it.off;
        it.plain() != AccountSetup { off, ..AccountSetup::default() }
    });
    let renamed = !fields(app, account).get(Part::Name).text.is_empty();
    let reset = (!account.own && (changed || renamed) && look.fixed.is_none())
        .then(|| put_back(look, move |app: &mut App, _: &mut Tx| app.reset_account(&id)))
        .map(|it| it.size(size::TARGET, size::TARGET));
    let id = account.id.clone();
    let remove = account.own.then(|| {
        let remove = Button::sign(&icons::TRASH_2, texts.remove_account)
            .kind(Kind::GhostDestructive)
            .size(Size::Xs)
            .build(look, move |app: &mut App| app.agents.removing = Some(id.clone()));
        held(look, remove.key("remove"))
    });
    let tail = row()
        .key("tail")
        .gap(6.0)
        .center_y()
        .children(version(account, look))
        .children(update::sign(app, account, false, look, layer))
        .children(reset)
        .children(remove);
    let named = row().key("named").grow(1.0).w(0.0).gap(8.0).center_y().child(sign).child(name.shrink());
    row().key("head").w_full().min_h(28.0).px(16.0).gap(12.0).center_y().child(named).child(tail)
}

/// Whether it can be used, and what to do if not.
fn status(app: &App, account: &Account, look: &Look) -> El {
    const WORDS: TextStyle = TextStyle { line_height: 19.0, ..font::SMALL };
    let (t, texts) = (&look.theme.t, look.texts);
    let state = state(app, account, look);
    let unchecked = account.unchecked.as_ref().map(|it| {
        let how = if it.newer { texts.version_newer } else { texts.version_older };
        format!("{how} ({})", it.checked)
    });
    let same = account.same_as.is_some() && account.problem.is_none();
    let more =
        state.more.into_iter().chain(unchecked).chain(same.then(|| texts.same_login_detail.to_owned()));
    let words = |it: String| {
        let words = text(it).key("detail").font(WORDS).color(t.muted_foreground).wrap().wrap_anywhere();
        words.selectable(true).shrink()
    };
    let fine = account.problem.is_none() && account.same_as.is_none() && !account.off();
    let said = match account.email.as_deref().filter(|_| fine) {
        Some(email) => {
            let first = text(texts.authenticated_as).key("as").font(WORDS).color(t.muted_foreground);
            let rest: Vec<_> = account.plan.clone().into_iter().chain(more).collect();
            let rest = (!rest.is_empty()).then(|| words(format!("· {}", rest.join(" · "))));
            let line = row().key("said").w_full().flex_wrap().gap(6.0).center_y();
            // Its target is higher than the line.
            line.min_h(19.0).child(first).child(whose(app, email, look).my(-3.0)).children(rest)
        }
        None => {
            let words = words(more.fold(state.said, |said, it| format!("{said} · {it}")));
            let dot = state.ink.map(|it| row().key("dot-place").h(18.0).center_y().child(dot(it)));
            row().key("said").w_full().gap(6.0).items_start().children(dot).child(words)
        }
    };
    let title = text(texts.status).key("name").font(font::UI_MEDIUM).color(t.foreground);
    // What installs it stands below.
    let act =
        (!(account.missing && setup::managed(app, account))).then(|| update::act(app, account, false, look));
    let act = act.flatten();
    let act = act.map(|it| it.key("act").w_full().pt(4.0));
    col().key("status").w_full().px(16.0).py(12.0).gap(4.0).child(title).child(said).children(act)
}

/// Whose login it is, once somebody wants to read that.
pub fn whose(app: &App, email: &str, look: &Look) -> El {
    let texts = look.texts;
    let words = [texts.email_hidden, texts.show_email, texts.hide_email];
    veiled(look, email, app.agents.email_shown, words, |app| app.agents.email_shown = !app.agents.email_shown)
}

/// A field for one part of what is typed about the account.
pub fn field(app: &App, account: &Account, look: &Look, part: Part, name: &str, hint: &str) -> El {
    let fields = fields(app, account);
    let mut kit = look.theme.kit.clone();
    kit.c.text_faint = look.theme.t.placeholder;
    let edit = TextInput::new(fields.get(part))
        .label(name)
        .placeholder(hint)
        .width(None)
        .on_edit(move |app: &mut App| app.account_field(part))
        .on_submit(|app: &mut App, _| app.keep_account());
    let secret = matches!(part, Part::Value(at) if fields.variables.get(at).is_some_and(|it| it.secret));
    let edit = if secret { edit.secure() } else { edit };
    let wrong = matches!(part, Part::Window) && fields.rejected;
    let edit = edit.invalid(wrong).build(&kit).key(part.key()).w_full().h(28.0).fill(ground(look));
    let edit = if wrong { edit } else { edit.border(1.0, look.theme.t.input) };
    // What was typed counts as soon as one is somewhere else.
    row().key("field").child(edit).on_focus_within_change(|app: &mut App, within, _: &mut Tx| {
        if !within {
            app.keep_account();
        }
    })
}

fn name(app: &App, account: &Account, look: &Look, layer: &mut Vec<El>) -> El {
    let usual = provider_name(&account.provider, look);
    let field = field(app, account, look, Part::Name, look.texts.display_name, &usual);
    let field = held(look, field.w(FIELD));
    let accent = account.setup.is_some().then(|| coloring::button(app, account, look, layer));
    let both = row().key("both").gap(8.0).center_y().children(accent).child(field);
    line(look, look.texts.display_name, None).key("name").child(both)
}

/// How its program is started.
fn runtime(app: &App, account: &Account, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let usual = provider_name(&account.provider, look);
    let row = |key: &'static str, part, name: &str, detail: &str, hint: &str| {
        let field = field(app, account, look, part, name, hint);
        line_with(look, name, Some(detail), None).key(key).child(held(look, field.w(FIELD)))
    };
    // Only these two let the user choose where their folder is. An added account has one of its own.
    let home = match account.provider.as_str() {
        "claude" => Some((texts.claude_home, texts.claude_home_detail, "~/.claude")),
        "codex" => Some((texts.codex_home, texts.codex_home_detail, "~/.codex")),
        _ => None,
    };
    let home = home.filter(|_| !account.own);
    let program = texts.program_path_detail.replacen("{}", &usual, 1);
    let command = care::command(&account.provider);
    let arguments = match account.provider.as_str() {
        "codex" => texts.codex_arguments_detail,
        _ => texts.arguments_detail,
    };
    let hint = if account.provider == "claude" { texts.claude_arguments_hint } else { "" };
    let first = row("program", Part::Program, texts.program_path, &program, command);
    let home = home.map(|(name, detail, hint)| row("home", Part::Home, name, detail, hint));
    let shadow = (account.provider == "codex").then(|| {
        row("shadow", Part::Shadow, texts.shadow_home, texts.shadow_home_detail, "~/.codex-personal")
    });
    let last = row("arguments", Part::Arguments, texts.arguments, arguments, hint);
    let sums = (account.provider == "claude").then(|| {
        let input = field(app, account, look, Part::Window, texts.window, texts.window_hint);
        let wrong = fields(app, account).rejected.then(|| {
            let words = text(texts.value_not_saved).key("wrong").font(font::TINY).wrap();
            words.color(look.theme.t.destructive_foreground).live_region(LiveRegion::Polite)
        });
        let input = col().key("input").w(FIELD).gap(4.0).child(input).children(wrong);
        let window = line_with(look, texts.window, Some(texts.window_detail), None);
        let window = window.key("window").child(held(look, input));
        [window, crate::settings::compact::own_row(app, account, look, layer)]
    });
    let sums = sums.into_iter().flatten();
    [first].into_iter().chain(home).chain(shadow).chain(sums).chain([last]).collect()
}
