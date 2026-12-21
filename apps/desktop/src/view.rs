use std::rc::Rc;

use crucible_chat::{Access, find_bar, gutter, request, transcript};
use crucible_diff::review;
use crucible_kit::{KeepsFocus, Look, button, counts};
use crucible_proto::Project;
use crucible_theme::{Theme, font, icons, size};
use rune::{Cursor, Cx, El, Titlebar, col, el, icon, row, spacer, text};
use rune_kit::SplitPane;

use crate::app::App;
use crate::attach;
use crate::context;
use crate::emblem::emblem;
use crate::others;
use crate::reason::said;
use crate::shortcuts::Shortcut;
use crate::{
    actions, agents, broken, commit, composer, info, making, moving, palette, preparing, project, restore,
    settings, sidebar, start, storage, tabs, themes, worktree,
};

const CHAT: Access<App> = Access {
    read: |app| &app.chat,
    write: |app| &mut app.chat,
    can_go_back: App::can_restore,
    go_back: App::go_back,
    can_branch_off: App::can_branch_off,
    branch_off: App::go_back,
    can_rewind: App::can_rewind,
    rewind: App::rewind,
    can_fork: App::can_fork_after,
    fork: App::fork_after,
    shows_changes: App::shows_changes,
    show_changes: App::show_changes_of,
    picture: |app, path| app.pictures.get(path),
    enlarge: |app, image| app.enlarged = Some(image),
    follow: App::follow_link,
    retry: App::retry,
};

const REVIEW: crucible_diff::Access<App> = crucible_diff::Access {
    read: |app| &app.review,
    write: |app| &mut app.review,
    choose: App::choose_changes,
    ignore_space: App::ignore_space,
    shared: App::shares_changes,
    can_discard: App::can_discard,
    discard: App::discard,
    open_file: App::open_file,
    send: App::send_comments,
    thread: true,
    file_history: None,
};

/// The window below the row of its own buttons. What opens at a button stays inside it: those buttons lie above
/// everything, and a row of a menu that reached under them could not be pressed.
pub const BELOW_BAR: &str = "below-bar";

pub fn view(app: &App, cx: &mut Cx<App>) -> El {
    // The window is still measured in points of the size it was last drawn at.
    let (wide, high) = cx.window_size();
    let room = (wide * app.drawn.get(), high * app.drawn.get());
    let zoom = app.settings.zoom_in(cx.system_text_scale(), room);
    app.drawn.set(zoom);
    cx.zoom(zoom);
    let (bar, own_buttons) = bar(app);
    if own_buttons {
        cx.titlebar_height(bar * zoom);
    } else {
        cx.set_titlebar(Titlebar::new(bar * zoom).controls(false));
    }
    let dark = app.settings.dark(cx.system_dark());
    // "Increase contrast" on macOS, a contrast theme on Windows, "High contrast" on GNOME.
    let build = if cx.system_increased_contrast() { Theme::clearer } else { Theme::new };
    // A contrast theme of Windows brings its own colours, and every app is to draw with them.
    let asked = app.contrast.or(cx.system_contrast());
    let ligatures = app.settings.ligatures.then(|| app.typeface(crate::typefaces::Slot::Code));
    let theme = match &asked {
        Some(asks) => Theme::forced(asks, ligatures),
        None => build(&app.colors(dark), dark, ligatures),
    };
    let look = Look {
        theme: Rc::new(theme),
        texts: app.settings.texts(cx.locale()),
        chat: app.settings.chat(),
        focus: asked.map_or(cx.focus_color(), |it| it.highlight),
        bar,
    };
    cx.caption_color(look.theme.text);
    let taken = cx.chrome_insets();
    let (lights, buttons) = match (app.lights, app.buttons) {
        (Some(it), _) => (it, 0.0),
        (None, Some(it)) => (0.0, it),
        (None, None) => (taken.leading, taken.trailing),
    };
    let mut layer = Vec::new();
    let room = cx.window_size().0 - sidebar::width(app);
    let column = info::fits(app, room);
    let width = width(app, room, column);
    let body = main(app, &look, width, cx.window_size().1, &mut layer);

    let chat = col()
        .key("chat")
        .on_drop_files(|app: &mut App, files, _| app.attach_files(files))
        .on_drop_hover(|app: &mut App, over, _| app.dropping = over)
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .child(header(app, &look, lights, buttons, column, &mut layer))
        .child(if column {
            let body = body.grow(1.0).min_w(0.0).h_full();
            let info = info::column(app, &look, &mut layer);
            row().key("with-info").w_full().grow(1.0).min_h(0.0).child(body).child(info)
        } else {
            body
        });
    let card = col().key("card").grow(1.0).min_w(0.0).min_h(0.0).h_full().fill(look.theme.card).child(
        if app.breakage.is_some() {
            broken::page(app, &look)
        } else if app.reviewing && app.open.is_some() {
            beside(app, &look, chat, room, buttons, &mut layer)
        } else {
            chat
        },
    );
    let bar = if lights > 0.0 || buttons > 0.0 { look.bar } else { 0.0 };
    settings::window(app, &look, cx.window_size(), bar, &mut layer);
    palette::palette(app, &look, &mut layer);
    making::dialog(app, &look, &mut layer);
    others::dialogs(app, &look, &mut layer);
    actions::dialog(app, &look, &mut layer);
    preparing::dialog(app, &look, &mut layer);
    moving::dialog(app, &look, &mut layer);
    crate::handing::dialog(app, &look, &mut layer);
    crate::screen::dialog(app, &look, &mut layer);
    agents::dialogs(app, &look, &mut layer);
    worktree::dialog(app, &look, &mut layer);
    restore::dialog(app, &look, &mut layer);
    storage::dialog(app, &look, &mut layer);
    themes::dialog(app, &look, &mut layer);
    attach::dialog(app, &look, cx.window_size(), &mut layer);
    let (wide, high) = cx.window_size();
    let below = el().key(BELOW_BAR).absolute(0.0, look.bar).size(wide, (high - look.bar).max(0.0));
    let window = row()
        .key("window")
        .on_window_focus(|app: &mut App, focused, _| app.focus(focused))
        .w_full()
        .h_full()
        .fill(look.theme.frame)
        .motion(app.settings.motion())
        .child(below)
        .children(sidebar::sidebar(app, &look, lights, &mut layer))
        .child(card)
        // Above both, as it stays where it is when the sidebar goes.
        .child(sidebar::toggle(app, &look, lights));
    #[cfg(debug_assertions)]
    layer.extend(app.buttons.map(|it| crate::demo::caption(it, &look)));
    #[cfg(debug_assertions)]
    layer.extend(app.lights.map(|_| crate::demo::lights(&look)));
    rune_kit::root(window, layer)
}

/// How high the row at the top of the window is, and whether the system draws its buttons into it. Windows has
/// lower ones than the others.
fn bar(app: &App) -> (f32, bool) {
    match app.buttons {
        Some(0.0) => (size::BAR, false),
        Some(_) => (size::BAR_WINDOWS, true),
        None if cfg!(windows) && app.lights.is_none() => (size::BAR_WINDOWS, true),
        None => (size::BAR, true),
    }
}

/// The chat with the changes next to it, or over it if there is no room for both.
fn beside(app: &App, look: &Look, chat: El, room: f32, buttons: f32, layer: &mut Vec<El>) -> El {
    let changes = |layer: &mut Vec<El>| {
        let changes = review(app, look, REVIEW, layer).grow(1.0).shrink().min_h(0.0);
        col().w_full().grow(1.0).min_h(0.0).child(changes).children(commit::bar(app, look))
    };
    let beside = tabs::beside(app, look, buttons, changes, layer);
    SplitPane::horizontal(1.0 - app.workspace / room, chat, beside)
        .key("workspace")
        .min_sizes(size::PANE_MIN, size::PANE_MIN)
        .overlay_below(2.0 * size::PANE_MIN)
        .on_overlay_dismiss(App::close_beside)
        .divider_color(look.theme.line)
        .label(look.texts.resize)
        .on_change(move |app: &mut App, ratio| app.workspace = (1.0 - ratio) * room)
        .on_double_press(|app: &mut App| app.workspace = size::WORKSPACE)
        .build(&look.theme.kit)
}

/// How wide the chat gets on a card this wide.
fn width(app: &App, room: f32, column: bool) -> f32 {
    if column {
        room - size::INFO - size::INFO_GAP
    } else if app.reviewing && app.open.is_some() && room >= 2.0 * size::PANE_MIN {
        (room - app.workspace).clamp(size::PANE_MIN, room - size::PANE_MIN)
    } else {
        room
    }
}

/// `lights` and `buttons` is what the window's own buttons take at the left and at the right. `known` says whether
/// the infos about the thread are beside the chat already.
fn header(app: &App, look: &Look, lights: f32, buttons: f32, known: bool, layer: &mut Vec<El>) -> El {
    let theme = &look.theme;
    let title =
        app.thread().map_or("", |it| if it.title.is_empty() { look.texts.new_thread } else { &it.title });
    let place = app.thread().and_then(|it| app.state.projects.get(&it.project?));
    // It leads to the page of the project.
    let place = place.map(|it| {
        let id = it.id;
        row()
            .key("place")
            .size(26.0, 26.0)
            .ml(-5.0)
            .center()
            .radius(6.0)
            .hover_fill(theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(it.name.clone())
            .help(it.name.clone())
            .keeps_focus()
            .child(emblem(app, it, look, 16.0))
            .on_press(move |app: &mut App| app.new_thread(Some(id)))
    });
    let start = if app.sidebar { 20.0 } else { sidebar::signs(lights) };
    // What is beside the chat has them instead.
    let end = if app.reviewing && app.open.is_some() { 16.0 } else { buttons.max(16.0) };
    row()
        .key("header")
        .w_full()
        .h(look.bar)
        .pl(start)
        .pr(end)
        .gap(5.0)
        .center_y()
        .window_drag()
        .children(place)
        .child(
            text(title.to_owned()).key("title").font(font::UI_MEDIUM).color(theme.text).truncate().shrink(),
        )
        .child(spacer())
        .children(app.open.and_then(|_| context::ring(app, look)))
        .children((app.open.is_some() && !known).then(|| info::menu(app, look, layer)))
        .children((app.open.is_some() && !app.reviewing).then(|| changes(app, look, !known)))
}

/// Opens the changes and says how many there are, unless that already stands elsewhere.
fn changes(app: &App, look: &Look, counted: bool) -> El {
    let (added, removed) = app.review.totals().unwrap_or_default();
    let face = row().key("changes").h(size::ROW).px(8.0).gap(8.0).center_y().radius(size::CONTROL_RADIUS);
    crucible_kit::toggled(look, face, app.reviewing)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{} +{added} −{removed}", look.texts.changes))
        .help(look.texts.toggle_changes)
        .keeps_focus()
        .on_press(App::toggle_changes)
        .children(counts(look, added, removed).filter(|_| counted))
        .child(icon(&icons::LAYOUT_SIDEBAR_RIGHT, size::ICON).color(look.theme.muted).a11y_hidden())
}

/// `high` is how high the window is.
fn main(app: &App, look: &Look, width: f32, high: f32, layer: &mut Vec<El>) -> El {
    if start::shown(app) {
        return start::page(app, look);
    }
    let open = app.open.is_some();
    let waiting = app.open.map_or(0, |thread| app.state.requests_of(thread).count());
    let keys = [Shortcut::Deny, Shortcut::Allow].map(|it| app.shortcuts.said(it, look.texts));
    let asks = app.asked().map(|it| request(&app.chat, it, look, CHAT, App::answer, waiting, keys));
    let dock = col()
        .key("dock")
        .w_full()
        .max_w(look.chat)
        .gap(8.0)
        .children(app.untrusted().map(|it| trust(it, look)))
        .children(app.undecided().map(|(project, setup)| preparing::card(project, setup, look)))
        .children(app.problem.as_ref().map(|it| problem(&said(it, look.texts), look)))
        .child(composer::composer(app, look, width, asks, layer));
    if open {
        let dock =
            row().key("dock-place").w_full().px(gutter(width)).pb(8.0).justify_center().child(dock.shrink());
        let body = col().key("main").w_full().grow(1.0).min_h(0.0);
        return body
            .children(find_bar(&app.chat, look, CHAT))
            .child(transcript(&app.chat, look, app.now, width, CHAT, composer::queue(app, look)))
            .child(dock);
    }
    if let Some(page) = crate::inbox::page(app, look) {
        return page;
    }
    if let Some(page) = crate::pulls::page(app, look, high < project::LOW, layer) {
        return page;
    }
    if let Some(page) = crate::issues::page(app, look, high < project::LOW) {
        return page;
    }
    if let Some(page) = crate::releases::page(app, look) {
        return page;
    }
    if let Some(page) = crate::stand::page(app, look, width, layer) {
        return page;
    }
    if let Some(page) = crate::history::page(app, look, layer) {
        return page;
    }
    #[cfg(debug_assertions)]
    if let Some(page) = crate::gallery::page(app, look) {
        return page;
    }
    project::page(app, look, dock, high < project::LOW, layer)
}

/// Asked once for each project before the first agent starts in it.
fn trust(project: &Project, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let id = project.id;
    col()
        .key("trust")
        .w_full()
        .gap(10.0)
        .padding(14.0)
        .radius(size::MESSAGE_RADIUS)
        .border(1.0, theme.line)
        .child(text(texts.trust).font(font::UI_MEDIUM).color(theme.text).wrap())
        .child(
            row()
                .key("folder")
                .w_full()
                .px(12.0)
                .py(8.0)
                .radius(size::CONTROL_RADIUS)
                .fill(theme.code)
                .child(
                    text(project.root.clone())
                        .font(font::CODE)
                        .color(theme.text)
                        .wrap()
                        .wrap_anywhere()
                        .shrink(),
                ),
        )
        .child(text(texts.trust_detail).font(font::UI).color(theme.muted).wrap())
        .child(row().key("actions").w_full().justify_end().child(
            button(look, texts.trust_yes, true, true, move |app: &mut App| app.trust(id)).key("trust-yes"),
        ))
}

fn problem(problem: &str, look: &Look) -> El {
    let theme = &look.theme;
    row()
        .key("problem")
        .w_full()
        .gap(8.0)
        .px(4.0)
        .role("alert")
        .child(row().h(20.0).center_y().child(icon(&icons::ALERT_TRIANGLE, size::ICON).color(theme.error)))
        .child(
            text(problem.to_owned())
                .font(font::UI)
                .color(theme.error)
                .wrap()
                .wrap_anywhere()
                .shrink()
                .selectable(true),
        )
}
