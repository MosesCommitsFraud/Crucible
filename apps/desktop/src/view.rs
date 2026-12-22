use std::rc::Rc;

use crucible_chat::{Access, After, find_bar, gutter, minimap, transcript};
use crucible_diff::review;
use crucible_kit::{Look, button};
use crucible_proto::Project;
use crucible_theme::{Theme, font, size};
use rune::{Cx, El, Titlebar, col, el, row, text};
use rune_kit::SplitPane;

use crate::app::App;
use crate::attach;
use crate::header::header;
use crate::{
    actions, agents, broken, commit, composer, deleting, environments, hero, info, making, moving, palette,
    preparing, project, quitting, restore, settings, sidebar, snooze, start, storage, sure, tabs, terminals,
    themes, toasts, worktree,
};

pub const CHAT: Access<App> = Access {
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
    skills: App::known_skills,
    copy_table: App::offer_table,
    enlarge_diagram: |app, source| app.enlarged_diagram = Some(source),
    run: App::run_in_terminal,
};

const REVIEW: crucible_diff::Access<App> = crucible_diff::Access {
    read: |app| &app.review,
    write: |app| &mut app.review,
    choose: App::choose_changes,
    refresh: App::look_at_changes,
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
    // Enter presses whatever button has the keyboard, on every system.
    cx.press_on_return();
    let (bar, own_buttons) = bar(app);
    if own_buttons {
        cx.titlebar_height(bar * zoom);
    } else {
        cx.set_titlebar(Titlebar::new(bar * zoom).controls(false));
    }
    let (tokens, dark) = app.seen(cx.system_dark());
    // "Increase contrast" on macOS, a contrast theme on Windows, "High contrast" on GNOME.
    let build = if cx.system_increased_contrast() { Theme::clearer } else { Theme::new };
    // A contrast theme of Windows brings its own colours, and every app is to draw with them.
    let asked = app.contrast.or(cx.system_contrast());
    let wishes = app.settings.wishes();
    let theme = match &asked {
        Some(asks) => Theme::forced(asks, wishes),
        None => build(&tokens, dark, wishes),
    };
    let look = Look {
        theme: Rc::new(theme),
        texts: app.texts(cx.locale()),
        chat: app.settings.chat(),
        wrap: app.settings.wrap,
        focus: asked.map_or(cx.focus_color(), |it| it.highlight),
        bar,
        fixed: None,
    };
    cx.caption_color(look.theme.text);
    let taken = cx.chrome_insets();
    let (lights, buttons) = match (app.lights, app.buttons) {
        (Some(it), _) => (it, 0.0),
        (None, Some(it)) => (0.0, it),
        (None, None) => (taken.leading, taken.trailing),
    };
    let mut layer = Vec::new();
    app.wide.set(cx.window_size().0);
    let room = cx.window_size().0 - sidebar::width(app);
    let pane = pane(app, room);
    app.roomy.set(info::fits(pane));
    let column = info::fits(pane) && info::is_there(app) && info::shown(app);
    let width = if column { info::lane(pane, look.chat) } else { pane };
    let below = terminals::high(app, &look, cx.window_size().1);
    let rest = cx.window_size().1 - below;
    let body = main(app, &look, width, rest, &mut layer);

    let chat = col()
        .key("chat")
        .on_drop_files(|app: &mut App, files, _| app.attach_files(files))
        .on_drop_hover(|app: &mut App, over, _| app.dropping = over)
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .child(header(app, &look, lights, buttons, &mut layer))
        .child(if column {
            let info = info::column(app, &look, pane, rest - look.bar, &mut layer);
            let body = col().key("lane").w(width).h_full().child(body);
            row().key("with-info").w_full().grow(1.0).min_h(0.0).child(body).child(info)
        } else {
            body
        })
        .children(terminals::drawer(app, &look, below))
        .children(crate::trouble::banner(app, &look, width));
    let card = col().key("card").grow(1.0).min_w(0.0).min_h(0.0).h_full().fill(look.theme.card).child(
        if app.breakage.is_some() {
            broken::page(app, &look)
        } else if app.beside() {
            beside(app, &look, chat, room, buttons, &mut layer)
        } else {
            chat
        },
    );
    let bar = if lights > 0.0 || buttons > 0.0 { look.bar } else { 0.0 };
    settings::window(app, &look, cx.window_size(), bar, &mut layer);
    sidebar::menus(app, &look, &mut layer);
    themes::panel(app, &look, cx.window_size(), &mut layer);
    palette::palette(app, &look, &mut layer);
    making::dialog(app, &look, &mut layer);
    environments::dialogs(app, &look, &mut layer);
    actions::dialog(app, &look, &mut layer);
    preparing::dialog(app, &look, &mut layer);
    settings::picture_dialog(app, &look, &mut layer);
    moving::dialog(app, &look, &mut layer);
    crate::handing::dialog(app, &look, &mut layer);
    crate::screen::dialog(app, &look, &mut layer);
    agents::dialogs(app, &look, &mut layer);
    worktree::dialog(app, &look, &mut layer);
    deleting::dialog(app, &look, &mut layer);
    sure::dialog(app, &look, &mut layer);
    snooze::dialog(app, &look, &mut layer);
    commit::dialogs(app, &look, &mut layer);
    restore::dialog(app, &look, &mut layer);
    storage::dialog(app, &look, &mut layer);
    themes::dialogs(app, &look, cx.window_size().0, &mut layer);
    attach::dialog(app, &look, cx.window_size(), &mut layer);
    attach::diagram_dialog(app, &look, cx.window_size(), &mut layer);
    toasts::stack(app, &look, cx.window_size().0, &mut layer);
    quitting::hint(app, &look, cx.window_size(), &mut layer);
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
        // Above both, as they stay where they are when the sidebar goes.
        .child(sidebar::edge(app, &look, high))
        .child(sidebar::toggle(app, &look, lights));
    #[cfg(debug_assertions)]
    layer.extend(app.buttons.filter(|it| *it > 0.0).map(|it| crate::demo::caption(it, &look)));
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
        col().w_full().grow(1.0).min_h(0.0).child(changes)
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
fn pane(app: &App, room: f32) -> f32 {
    if app.beside() && room >= 2.0 * size::PANE_MIN {
        (room - app.workspace).clamp(size::PANE_MIN, room - size::PANE_MIN)
    } else {
        room
    }
}

/// `high` is how high the window is.
fn main(app: &App, look: &Look, width: f32, high: f32, layer: &mut Vec<El>) -> El {
    if start::shown(app) {
        return start::page(app, look);
    }
    let open = app.open.is_some();
    let asks = crate::question::panel(app, look, high);
    crate::approval::menus(app, look, layer);
    crate::table::menu(app, look, layer);
    let dock = col()
        .key("dock")
        .w_full()
        .max_w(look.chat)
        .gap(8.0)
        .children(app.untrusted().map(|it| trust(it, look)))
        .children(app.undecided().map(|(project, setup)| preparing::card(project, setup, look)))
        .child(composer::composer(app, look, width, asks, layer));
    if open {
        let after: Option<After<App>> =
            if crate::queue::queue(app, look).is_empty() { None } else { Some(crate::queue::queue) };
        let dock =
            row().key("dock-place").w_full().px(gutter(width)).pb(20.0).justify_center().child(dock.shrink());
        let dock = dock.on_layout_tx(|app: &mut App, [_, _, _, high], tx| {
            if app.dock.replace(high) == high {
                tx.live_only();
            }
        });
        let body = col().key("main").w_full().grow(1.0).min_h(0.0);
        return body
            .children(find_bar(&app.chat, look, CHAT))
            .child(transcript(&app.chat, look, app.now, width, CHAT, after))
            .child(dock)
            .children(minimap(&app.chat, look, width, CHAT));
    }
    if let Some(page) = crate::settled::page(app, look, layer) {
        return page;
    }
    if let Some(page) = crate::inbox::page(app, look) {
        return page;
    }
    if let Some(page) = crate::pulls::page(app, look, high < project::LOW, layer) {
        return page;
    }
    if let Some(page) = crate::pull_list::page(app, look, width, layer) {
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
    if let Some(page) = project::page(app, look, layer) {
        return page;
    }
    if let Some(page) = crate::first::page(app, look) {
        return page;
    }
    hero::page(app, look, dock, width, high, layer)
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
