//! Where messages are written, with what the agent may do and which model it uses.

use crucible_kit::{Look, Texts, icon_button};
use crucible_proto::{Mode, Queued, RequestKind, TurnId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Key, KeyEvent, Tx, col, icon, row, spacer, text};
use rune_kit::{Combobox, ComboboxOption, Menu, MenuItem, Placement, Select, SelectOption, TextArea};

use crate::app::{App, Connection, Setup};
use crate::attach::{attached, blind, shown};
use crate::overview;
use crate::picker::picker;

/// One line until something is written. `asks` is what the agent wants to know, in the same frame.
/// `width` is that of the chat. Sending always has its place, what can also be looked up gives way.
pub fn composer(app: &App, look: &Look, width: f32, asks: Option<El>, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let working = app.open.is_some() && app.chat.working();
    let hint = match app.asked().map(|it| &it.kind) {
        Some(RequestKind::Question { .. }) => texts.own_answer,
        Some(_) => texts.instead,
        None => texts.message,
    };
    let input = TextArea::new(app.draft())
        .plain()
        .label(texts.message)
        .placeholder(hint)
        .auto_grow(1, 10)
        .width(None)
        .on_edit(App::draft_mut)
        .on_submit(|app: &mut App, _| app.send())
        .on_input_paste(|app: &mut App, content, _| app.paste(content))
        .build(&theme.kit)
        .key("input")
        .on_key_preview(App::choose_by_key);
    let send = round(&icons::ARROW_UP, if working { texts.queue } else { texts.send }, app.can_send(), look)
        .key("send")
        .on_press(|app: &mut App| app.send());
    let stop = round(&icons::PLAYER_STOP_FILLED, texts.stop, true, look)
        .key("stop")
        .on_press(|app: &mut App| app.stop());
    let clip = icon_button(look, &icons::PLUS, texts.attach)
        .key("attach")
        .on_press(|app: &mut App, tx: &mut Tx| app.pick_files(tx));
    let controls = row()
        .key("controls")
        .gap(4.0)
        .center_y()
        .children(picker(app, look, width >= size::CHAT_TIGHTER, layer))
        .child(modes(app, look, width >= size::CHAT_TIGHT, layer))
        .children((working && !app.can_send()).then_some(stop))
        .children((!working || app.can_send()).then_some(send));
    // The text keeps its place in the tree, so that typing goes on while everything else moves below it.
    let tall = app.written() || app.draft().text.contains('\n');
    let input = row().key("text").grow(1.0).min_w(0.0).child(input);
    let (line, below) = if tall {
        let below = row().key("actions").w_full().center_y().child(clip).child(spacer()).child(controls);
        (row().child(input), Some(below))
    } else {
        (row().gap(4.0).child(clip).child(input).child(controls), None)
    };
    let field = col()
        .key("write")
        .w_full()
        .px(6.0)
        .py(6.0)
        .gap(4.0)
        .children(attached(app, look))
        .children(blind(app, look))
        .child(line.key("line").w_full().center_y())
        .children(below);
    let field = col()
        .key("box")
        .w_full()
        .radius(size::MESSAGE_RADIUS)
        .fill(theme.card)
        .border(1.0, if app.dropping { theme.text } else { theme.line })
        .children(asks)
        .child(field);
    col().key("composer").w_full().gap(6.0).child(field).children(place(app, look, layer))
}

impl App {
    /// A number answers a question, unless something is being written.
    fn choose_by_key(&mut self, key: &KeyEvent, _: &mut Tx) -> bool {
        let Key::Text(text) = &key.key else { return false };
        let Some(number) = ('1'..='9').position(|it| text.as_str().eq(it.encode_utf8(&mut [0; 4]))) else {
            return false;
        };
        let Some(request) = self.asked().filter(|_| !self.written()).cloned() else { return false };
        self.chat.choose_number(&request, number)
    }
}

/// Where a new thread works. An open one says it in its header.
fn place(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    /// Instead of the id of a project.
    const FREE: &str = "free";
    if app.open.is_some() || app.connection != Connection::Connected {
        return None;
    }
    let projects = overview::projects(app).into_iter();
    let mut options: Vec<_> =
        projects.map(|it| SelectOption::new(it.id.to_string(), it.name.clone())).collect();
    options.push(SelectOption::new(FREE, look.texts.without_project));
    let chosen = if app.free { Some(FREE.to_owned()) } else { app.project().map(|it| it.to_string()) };
    let select = Select::options("place", options)
        .label(look.texts.projects)
        .placeholder(look.texts.project)
        .current(chosen.as_deref())
        .open_state(&app.places, |app: &mut App| &mut app.places)
        .on_choose(|app: &mut App, id, _| {
            let chosen = app.state.projects.keys().copied().find(|it| it.to_string() == id);
            if chosen.is_some() || id == FREE {
                app.choose_project(chosen);
            }
        })
        .build(&look.theme.kit, layer);
    let glyph = |it| icon(it, 14.0).color(look.theme.muted).a11y_hidden();
    let line = row().key("where").w_full().pl(10.0).center_y().child(glyph(&icons::FOLDER)).child(select);
    if app.origin.is_some() {
        let said = text(look.texts.earlier_files).font(font::UI_MEDIUM).color(look.theme.text);
        let not = icon_button(look, &icons::X, look.texts.current_files)
            .key("no-origin")
            .on_press(|app: &mut App| app.origin = None);
        let branch = glyph(&icons::GIT_BRANCH);
        return Some(line.child(
            row().key("origin").pl(8.0).gap(6.0).min_w(0.0).shrink().center_y().children([
                branch,
                said.truncate().shrink(),
                not,
            ]),
        ));
    }
    Some(
        line.children(
            spot(app, look, layer).map(|it| {
                row().key("spot-place").pl(8.0).center_y().child(glyph(&icons::GIT_BRANCH)).child(it)
            }),
        )
        .children(base(app, look, layer))
        .children(app.lacks_git().then(|| {
            let said = text(look.texts.without_git).font(font::SMALL).color(look.theme.muted);
            said.key("without-git").pl(8.0).truncate().shrink()
        })),
    )
}

/// The project's own folder, or a worktree for this thread alone. Without Git there is only the folder.
fn spot(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    const APART: &str = "apart";
    let texts = look.texts;
    let here = match &app.repository()?.branch {
        Some(branch) => format!("{} ({branch})", texts.project_folder),
        None => texts.project_folder.into(),
    };
    let options = vec![SelectOption::new("here", here), SelectOption::new(APART, texts.own_worktree)];
    let select = Select::options("spot", options)
        .label(texts.workplace)
        .current(Some(if app.apart { APART } else { "here" }))
        .open_state(&app.spots, |app: &mut App| &mut app.spots)
        .on_choose(|app: &mut App, id, _| app.apart = id == APART)
        .build(&look.theme.kit, layer);
    Some(select)
}

/// The branch that a worktree of its own starts at, and is compared with later.
fn base(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let found = app.repository().filter(|it| app.apart && !it.branches.is_empty())?;
    let chosen = app.base().or(found.branch.as_ref());
    let name = chosen.map_or_else(|| texts.no_branch.to_owned(), |it| format!("{} {it}", texts.from_branch));
    let options: Vec<ComboboxOption> =
        found.branches.iter().map(|it| ComboboxOption::new(it.clone(), it.clone())).collect();
    let trigger = row()
        .h(size::ROW)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .child(text(name).font(font::UI_MEDIUM).color(theme.text).truncate().shrink())
        .child(icon(&icons::CHEVRON_DOWN, 14.0).color(theme.muted).a11y_hidden());
    let choice = Combobox::new("base", &app.bases, &options, |app: &mut App| &mut app.bases)
        .label(texts.base_branch)
        .current(chosen.map(String::as_str))
        .search_placeholder(texts.search_branch)
        .empty_message(texts.nothing_found)
        .width(320.0)
        .trigger(trigger)
        .on_choose(|app: &mut App, id, _| app.base = Some(id.to_owned()))
        .build(&theme.kit, layer);
    Some(row().key("base-place").min_w(0.0).shrink().child(choice))
}

/// What the agent waits for, and the messages that wait for the running turn, where they will end up.
pub fn queue(app: &App, look: &Look) -> Vec<El> {
    let steer = app.account().is_some_and(|it| it.capabilities.steer);
    let queue = app.thread().map(|it| it.queue.as_slice()).unwrap_or_default();
    let waits = app.asked().map(|it| match it.kind {
        RequestKind::Question { .. } => look.texts.awaits_answer,
        _ => look.texts.awaits_permission,
    });
    let waits = waits.map(|it| text(it).key("waits").font(font::UI).color(look.theme.muted));
    waits.into_iter().chain(queue.iter().map(|it| queued(app, it, steer, look))).collect()
}

fn queued(app: &App, waiting: &Queued, steer: bool, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let turn = waiting.turn;
    let action = |label: &str, key: &str, act: fn(&mut App, TurnId)| {
        row()
            .key(key.to_owned())
            .h(24.0)
            .px(8.0)
            .center_y()
            .radius(6.0)
            .hover(theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(label)
            .focusable(true)
            .child(text(label.to_owned()).font(font::SMALL).color(theme.text))
            .on_press(move |app: &mut App| act(app, turn))
    };
    let actions = row()
        .key("actions")
        .w_full()
        .center_y()
        .child(text(texts.queued).font(font::SMALL).color(theme.muted))
        .child(spacer())
        .children(steer.then(|| action(texts.send_now, "now", App::send_now)))
        .child(action(texts.edit, "edit", App::edit_queued))
        .child(action(texts.remove, "remove", |app, turn| app.unqueue(turn)));
    let bubble = col()
        .key("bubble")
        .max_w(look.chat * 0.85)
        .shrink()
        .pl(14.0)
        .pr(6.0)
        .pt(9.0)
        .pb(4.0)
        .gap(4.0)
        .radius(size::MESSAGE_RADIUS)
        .border(1.0, theme.muted.alpha(0.5))
        .border_dash(4.0, 3.0)
        .children((!waiting.attachments.is_empty()).then(|| {
            let files = waiting.attachments.iter();
            let files = files.map(|it| shown(app, look, it, size::ROW).key(it.path.clone()));
            row().key("attached").pr(8.0).gap(6.0).flex_wrap().children(files)
        }))
        .children((!waiting.text.is_empty()).then(|| {
            text(waiting.text.clone())
                .key("said")
                .font(font::CHAT)
                .color(theme.muted)
                .wrap()
                .wrap_anywhere()
                .pr(8.0)
        }))
        .child(actions);
    row().key(turn.to_string()).w_full().justify_end().child(bubble)
}

fn round(glyph: &'static Icon, label: &str, enabled: bool, look: &Look) -> El {
    let theme = &look.theme;
    row()
        .size(size::ROW, size::ROW)
        .center()
        .radius(size::CONTROL_RADIUS)
        .fill(if enabled { theme.primary } else { theme.raised })
        .role("button")
        .label(label)
        .help(label)
        .disabled(!enabled)
        .focusable(enabled)
        .cursor(if enabled { Cursor::Pointer } else { Cursor::Default })
        .child(
            icon(glyph, size::ICON).color(if enabled { theme.on_primary } else { theme.muted }).a11y_hidden(),
        )
}

fn modes(app: &App, look: &Look, worded: bool, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let current = app.setup().mode;
    let offers = app.account().map(|it| &it.capabilities);
    let trigger = row()
        .h(size::ROW)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", texts.mode, mode(current, texts).0))
        .focusable(true)
        .child(if worded {
            text(mode(current, texts).0).key("word").font(font::UI).color(theme.text)
        } else {
            icon(sign(current), size::ICON).color(theme.text).a11y_hidden()
        })
        .child(icon(&icons::CHEVRON_DOWN, 14.0).color(theme.muted).a11y_hidden());
    let mut menu = Menu::new("modes")
        .label(texts.mode)
        .trigger(trigger)
        .placement(Placement::TopEnd)
        .min_width(280.0)
        .open_state(&app.modes, |app: &mut App| &mut app.modes);
    for it in [Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Automatic, Mode::Full] {
        let (name, detail) = mode(it, texts);
        let offered = it == current || offers.is_some_and(|offers| offers.modes.contains(&it));
        menu = menu.item(
            MenuItem::new(name)
                .key(format!("mode-{it:?}").to_lowercase())
                .description(if offered { detail } else { texts.not_offered })
                .radio(it == current)
                .aria_disabled(!offered)
                .on_select(move |app: &mut App| app.configure(Setup { mode: it, ..app.setup() })),
        );
    }
    menu.build(&theme.kit, layer)
}

/// Stands for the mode where its name has no room.
fn sign(mode: Mode) -> &'static Icon {
    match mode {
        Mode::ReadOnly => &icons::EYE,
        Mode::Supervised => &icons::SHIELD,
        Mode::AcceptEdits => &icons::PENCIL,
        Mode::Automatic => &icons::BOLT,
        Mode::Full => &icons::ALERT_TRIANGLE,
    }
}

/// What a mode is called and what it means.
fn mode(mode: Mode, texts: &Texts) -> (&'static str, &'static str) {
    match mode {
        Mode::ReadOnly => (texts.read_only, texts.read_only_detail),
        Mode::Supervised => (texts.supervised, texts.supervised_detail),
        Mode::AcceptEdits => (texts.accept_edits, texts.accept_edits_detail),
        Mode::Automatic => (texts.automatic, texts.automatic_detail),
        Mode::Full => (texts.full_access, texts.full_access_detail),
    }
}
