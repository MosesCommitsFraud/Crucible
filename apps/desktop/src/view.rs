use std::rc::Rc;

use crucible_chat::{Access, After, Around, GUTTER, find_bar, minimap, transcript};
use crucible_kit::{Look, button};
use crucible_proto::Project;
use crucible_theme::{Theme, Tokens, Wishes, font, size};
use rune::{Color, Cx, Edge, El, PointerButton, SystemContrast, Titlebar, col, el, row, text};

use crate::afar::PICTURE;
use crate::app::App;
use crate::attach;
use crate::beyond;
use crate::enlarged::Enlarged;
use crate::header::header;
use crate::picture_menu::image_at;
use crate::sliding::{Drawn, Slide};
use crate::{
    actions, agents, broken, commit, composer, deleting, desk, environments, hero, info, moving, palette,
    preparing, previews, project, quitting, restore, settings, sidebar, snooze, start, storage, sure, tabs,
    terminals, themes, toasts, worktree,
};

pub const CHAT: Access<App> = Access {
    // The pill above the field does.
    says_status: false,
    read: |app| &app.chat,
    write: |app| &mut app.chat,
    can_go_back: App::can_restore,
    go_back: App::go_back,
    can_branch_off: App::can_branch_off,
    branch_off: App::go_back,
    has_answer: App::has_answer,
    show_answer: App::show_answer,
    can_rewind: App::can_rewind,
    rewind: App::rewind,
    can_fork: App::can_fork_after,
    fork: App::fork_after,
    can_reply: App::can_reply,
    reply: App::reply_to,
    shows_changes: App::shows_changes,
    show_changes: App::show_changes_of,
    picture: |app, path| app.pictures.get(&app.file_here(path, None, PICTURE)?.to_string_lossy()),
    image_at: |app, source| image_at(app, &app.thread()?.workdir, source),
    clip: |app, look, source| previews::in_talk(app, look, &app.thread()?.workdir, source),
    film: previews::tile,
    enlarge: App::enlarge,
    enlarge_one_of: |app, images, at| app.enlarged = Some(Enlarged::new(images, at, false)),
    offer_picture: App::offer_picture,
    follow: App::follow_link,
    offer_link: App::offer_link,
    hover_link: App::hover_link,
    numbers: App::has_numbers,
    retry: App::retry,
    open_agent: |app, item, _| app.open_helper(item),
    title_of: |app, thread| app.state.threads.get(&thread).map(|it| it.title.as_str()),
    skills: App::known_skills,
    logo: App::logo_of,
    copy_table: App::offer_table,
    enlarge_diagram: |app, source| app.enlarged_diagram = Some(source),
    page: App::page,
    page_lane: |app, room| app.settings.page_lane(room),
    enlarge_page: |app, page| app.enlarged_page = Some(crate::html::Enlarged { page, zoom: 100 }),
    run: App::run_in_terminal,
    // The settings are those of this computer.
    can_sign_in: |app| app.elsewhere().is_none(),
    sign_in: App::sign_in_from_chat,
};

pub const REVIEW: crucible_diff::Access<App> = crucible_diff::Access {
    read: |app| &app.review,
    write: |app| &mut app.review,
    choose: App::pick_changes,
    refresh: App::look_at_changes,
    ignore_space: App::ignore_space,
    shared: App::shares_changes,
    can_discard: App::can_discard,
    discard: App::discard,
    open_file: App::open_file,
    send: App::send_comments,
    quote: App::quote_change,
    can_quote: |app| app.open.is_some() && app.question().is_none(),
    thread: true,
    scopes: Some(crucible_diff::Scopes { offers: App::offered_changes, against: beyond::changes::bar }),
    file_history: None,
    start: None,
    can_comment: true,
    piece: None,
    talk: None,
    ticked: None,
    typed: None,
    above: None,
    fetch: None,
};

/// The window below the row of its own buttons. What opens at a button stays inside it: those buttons lie above
/// everything, and a row of a menu that reached under them could not be pressed.
pub const BELOW_BAR: &str = "below-bar";

/// The theme of a window and the colour around what has the keyboard, with what the system asks of every program.
/// `contrast` stands in for a contrast theme of the system.
pub fn dressed<S>(
    cx: &mut Cx<S>,
    (tokens, dark): (&Tokens, bool),
    contrast: Option<SystemContrast>,
    wishes: Wishes,
) -> (Theme, Color) {
    // "Increase contrast" on macOS, a contrast theme on Windows, "High contrast" on GNOME.
    let build = if cx.system_increased_contrast() { Theme::clearer } else { Theme::new };
    // A contrast theme of Windows brings its own colours, and every app is to draw with them.
    let asked = contrast.or(cx.system_contrast());
    let theme = match &asked {
        Some(asks) => Theme::forced(asks, wishes),
        None => build(tokens, dark, wishes),
    };
    // Whatever brings no ring of its own has the same one.
    let focus = theme.calm.keys;
    cx.focus_ring(2.0, 1.0, focus);
    (theme, focus)
}

pub fn view(app: &App, cx: &mut Cx<App>) -> El {
    app.previews.begin(cx.is_full_screen());
    app.afar.begin();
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
    app.dark.set(dark);
    // Who asks the system for less to see through gets the theme without its picture.
    let scene = if cx.system_reduced_transparency() { None } else { app.scene(dark) };
    let wishes = Wishes { scene, ..app.settings.wishes() };
    let (theme, focus) = dressed(cx, (&tokens, dark), app.contrast, wishes);
    let look = Look {
        theme: Rc::new(theme),
        texts: app.texts(cx.locale()),
        chat: app.settings.chat(),
        info: app.settings.face.wide(),
        wrap: app.settings.wrap,
        math: app.settings.math,
        focus,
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
    // What the chat has open lies above everything, and so it would lie above the settings as well.
    let mut covered = Vec::new();
    let behind = if app.page.is_some() { &mut covered } else { &mut layer };
    app.wide.set(cx.window_size().0);
    app.tall.set(cx.window_size().1);
    let slide = app.slide(drawn(app, cx.window_size()));
    let room = cx.window_size().0 - sidebar::taken(app);
    let stands = tabs::place(app, cx.window_size().0, room);
    // The panel in its place leaves nothing of the chat to be seen.
    let width =
        app.beside_list().map_or_else(|| tabs::width(stands, room), |it| desk::panel::beside(app, it, room));
    let mut chat = (stands != tabs::Place::Alone)
        .then(|| chat(app, &look, width, cx.window_size().1, (lights, buttons), slide, behind));
    if let Some(on) = app.beside_list() {
        let frame = desk::panel::Frame { lights, buttons, high: cx.window_size().1 };
        chat = chat.map(|list| desk::panel::split(app, (on, room), &look, list, &frame, behind));
    }
    let panel = tabs::body(app, &look, stands, (cx.window_size().0, room), (lights, buttons), behind);
    let panel = match stands {
        tabs::Place::Alone => panel,
        _ => slide.beside("panel-place", Edge::Trailing, room - width, panel),
    };
    let card = col().key("card").grow(1.0).min_w(0.0).min_h(0.0).h_full();
    // The settings are as clear as the threads beside them, so what they stand in front of makes way.
    let (ground, hides) = match app.page {
        Some(_) => (look.theme.sheet, look.theme.scene.is_some()),
        None => (look.theme.main, false),
    };
    let card = ground.under(card).child(if app.breakage.is_some() {
        broken::page(app, &look)
    } else {
        let panes = row().key("panes").w_full().h_full().children(chat).children(panel);
        if hides { panes.opacity(0.0) } else { panes }
    });
    let calm = cx.is_reduced_motion();
    app.voice.wave.calm.set(calm);
    let pane = settings::pane(app, &look, (room, cx.window_size().1), (lights, buttons), calm, &mut layer);
    let card = card.children(pane);
    app.talks.set(app.talks.get() && stands != tabs::Place::Alone && app.breakage.is_none());
    // The settings take all presses in the card, so it stands above that.
    layer.extend(crate::voice::far_pill(app, &look, room, cx.window_size()));
    let bar = if lights > 0.0 || buttons > 0.0 { look.bar } else { 0.0 };
    crate::cite::tools(app, &look, cx, &mut layer);
    crate::cite::comment::view(app, &look, cx, &mut layer);
    tabs::sheet(app, &look, stands, bar, &mut layer);
    sidebar::menus(app, &look, &mut layer);
    crate::areas::over(app, &look, &mut layer);
    crate::terminals::menus(app, &look, &mut layer);
    crate::choice::menu(app, &look, &mut layer);
    themes::panel(app, &look, cx.window_size(), &mut layer);
    palette::palette(app, &look, cx.window_size(), bar, &mut layer);
    crate::recent::list(app, &look, cx.window_size(), bar, &mut layer);
    environments::dialogs(app, &look, &mut layer);
    crate::hosts::dialogs(app, &look, &mut layer);
    actions::view::dialog(app, &look, &mut layer);
    settings::tracked::dialog(app, &look, &mut layer);
    preparing::dialog(app, &look, &mut layer);
    crate::placing::view::dialog(app, &look, &mut layer);
    settings::picture_dialog(app, &look, &mut layer);
    settings::rows_dialog(app, &look, &mut layer);
    settings::shape_dialog(app, &look, &mut layer);
    moving::dialog(app, &look, &mut layer);
    crate::background::dialog(app, &look, &mut layer);
    moving::project::dialog(app, &look, &mut layer);
    crate::handing::dialog(app, &look, &mut layer);
    crate::screen::dialog(app, &look, cx.window_size(), &mut layer);
    agents::dialogs(app, &look, &mut layer);
    crate::pasted::dialog(app, &look, &mut layer);
    crate::settings::tool_dialogs(app, &look, &mut layer);
    crate::settings::chores_dialog(app, &look, &mut layer);
    worktree::dialog(app, &look, &mut layer);
    crate::plan::save::dialog(app, &look, &mut layer);
    deleting::dialog(app, &look, &mut layer);
    sure::dialog(app, &look, &mut layer);
    crate::updates::sign::question(app, &look, &mut layer);
    crate::everything::dialog::dialog(app, &look, &mut layer);
    snooze::dialog(app, &look, &mut layer);
    commit::dialogs(app, &look, &mut layer);
    crate::checkout::dialog(app, &look, &mut layer);
    restore::dialog(app, &look, &mut layer);
    storage::dialog(app, &look, &mut layer);
    themes::dialogs(app, &look, cx.window_size().0, &mut layer);
    crate::enlarged::dialog(app, &look, cx.window_size(), &mut layer);
    previews::full_dialog(app, &look, cx.window_size(), &mut layer);
    crate::picture_menu::overlay(app, &look, &mut layer);
    crate::link_menu::overlay(app, &look, &mut layer);
    crate::carry::handle(app, &look, &mut layer);
    crate::peek::card(app, &look, &mut layer);
    attach::diagram_dialog(app, &look, cx.window_size(), &mut layer);
    crate::html::dialog(app, &look, cx.window_size(), &mut layer);
    crate::pull_list::hints::overlays(app, &look, &mut layer);
    crate::links::menu(app, &look, &mut layer);
    crate::links::dialog(app, &look, &mut layer);
    toasts::stack(app, &look, cx.window_size().0, &mut layer);
    quitting::hint(app, &look, cx.window_size(), &mut layer);
    let (wide, high) = cx.window_size();
    let rail = sidebar::rail(app, &look, lights, &mut layer);
    let sidebar = sidebar::sidebar(app, &look, lights, &mut layer);
    let below = el().key(BELOW_BAR).absolute(0.0, look.bar).size(wide, (high - look.bar).max(0.0));
    let window = row()
        .key("window")
        .w_full()
        .h_full()
        .fill(look.theme.frame)
        .motion(app.settings.motion())
        .children(crate::scene::behind(app, &look, (wide, high), cx.env().scale))
        .child(below)
        .children(rail)
        .children(slide.beside("sidebar-place", Edge::Leading, sidebar::width(app), sidebar))
        .child(card)
        // Above both, as they stay where they are when the sidebar goes.
        .children((!start::shown(app)).then(|| sidebar::edge(app, &look, high)))
        .children((!start::shown(app)).then(|| sidebar::toggle(app, &look, lights)));
    #[cfg(debug_assertions)]
    layer.extend(app.buttons.filter(|it| *it > 0.0).map(|it| crate::demo::caption(it, &look)));
    #[cfg(debug_assertions)]
    layer.extend(app.lights.map(|_| crate::demo::lights(&look)));
    // Only the outermost element hears these.
    rune_kit::root(window, layer)
        .on_window_focus(|app: &mut App, focused, tx| {
            app.focus(focused);
            if focused {
                app.come_back(tx);
                crate::screen::offer(app, tx);
            }
        })
        .on_paste_content(|app: &mut App, content, tx| app.paste_on(content, tx))
        // The buttons at the side of a mouse.
        .on_button(|app: &mut App, button, _| {
            match button {
                PointerButton::Back if app.can_go_to_last() => app.go_to_last(),
                PointerButton::Forward if app.can_go_to_next() => app.go_to_next(),
                _ => return false,
            }
            true
        })
}

/// The open thread or whatever page there is in its place, this wide and high.
fn chat(
    app: &App,
    look: &Look,
    wide: f32,
    high: f32,
    (lights, buttons): (f32, f32),
    slide: Slide,
    layer: &mut Vec<El>,
) -> El {
    let below = terminals::high(app, look, high);
    let rest = high - below;
    let room = rest - look.bar;
    app.details.room.set(room);
    app.roomy.set(info::fits(wide, look.info) && info::has_height(room));
    let column = app.roomy.get() && info::is_there(app) && info::shown(app);
    let width = if column { info::lane(wide, look.chat, look.info) } else { wide };
    let page = page(app, look, width, layer);
    let talks = page.is_none();
    app.talks.set(talks && app.page.is_none());
    let body = page.unwrap_or_else(|| main(app, look, width, rest, layer));
    let head = header(app, look, lights, buttons, layer);
    let body = if column {
        let info = info::column(app, look, wide, room, layer);
        let body = col().key("lane").w(width).h_full().child(body);
        row().key("with-info").w_full().grow(1.0).min_h(0.0).child(body).child(info)
    } else {
        body
    };
    let around = crate::floating::view::Chat {
        wide,
        high: rest - look.bar,
        above: look.bar,
        lane: width,
        infos: column,
    };
    let floating = crate::floating::view::view(app, look, &around, layer);
    let whole = col()
        .key("chat")
        .on_drop_files(|app: &mut App, files, _| app.attach_files(files))
        .on_drop_hover(|app: &mut App, over, _| app.dropping = over)
        .w(wide)
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .child(head)
        .child(body)
        .children(slide.below("drawer-place", below, terminals::drawer(app, look, below)))
        .children((!talks).then(|| crate::trouble::banner(app, look, width)).flatten())
        .children(floating)
        .children(attach::drop_here(app, look, (wide, rest)));
    slide.beside_it(whole, wide)
}

/// What decides how the window is divided.
fn drawn(app: &App, (wide, high): (f32, f32)) -> Drawn {
    let rack = app.rack();
    Drawn {
        open: [sidebar::shown(app), app.beside(), rack.is_some_and(|it| it.open)],
        sizes: [
            wide,
            high,
            sidebar::wide(app),
            app.panel_wide().unwrap_or_default(),
            rack.and_then(|it| it.high).unwrap_or_default(),
        ],
        thread: app.open,
        ..Drawn::default()
    }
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

/// `high` is how high the window is.
/// What is there instead of a conversation or a new one.
fn page(app: &App, look: &Look, width: f32, layer: &mut Vec<El>) -> Option<El> {
    if start::shown(app) {
        return Some(start::page(app, look, width));
    }
    if app.open.is_some() {
        return None;
    }
    let page = crate::settled::page(app, look, layer)
        .or_else(|| crate::reviews::page(app, look))
        .or_else(|| crate::inbox::page(app, look, layer))
        .or_else(|| crate::pull_list::page(app, look, width, layer))
        .or_else(|| crate::issue_list::page(app, look, width, layer))
        .or_else(|| crate::releases::page(app, look))
        .or_else(|| crate::stand::page(app, look, width, layer))
        .or_else(|| crate::history::page(app, look, layer));
    #[cfg(debug_assertions)]
    let page = page.or_else(|| crate::gallery::page(app, look));
    page.or_else(|| project::page(app, look, layer)).or_else(|| crate::first::page(app, look))
}

fn main(app: &App, look: &Look, width: f32, high: f32, layer: &mut Vec<El>) -> El {
    let open = app.open.is_some();
    if let Some(thread) = app.open {
        crate::approval::menus(app, look, thread, layer);
    }
    crate::aside::menus(app, look, layer);
    crate::table::menu(app, look, layer);
    layer.extend(crate::table::painted(app, look));
    let dock = col()
        .key("dock")
        .w_full()
        .max_w(look.chat)
        .gap(8.0)
        .children(app.untrusted().map(|it| trust(it, look)))
        .children(app.undecided().map(|(project, setup)| preparing::card(project, setup, look)))
        .child(composer::composer(app, look, (width, high), layer));
    if open {
        let after: Option<After<App>> =
            if crate::queue::queue(app, look).is_empty() { None } else { Some(crate::queue::queue) };
        let dock = row().key("dock-place").w_full().px(GUTTER).pb(20.0).justify_center().child(dock.shrink());
        let dock = dock.on_layout_tx(|app: &mut App, [_, _, _, high], tx| {
            if app.dock.replace(high) == high {
                tx.live_only();
            }
        });
        let around = Around { before: moved(app, look), after };
        let talk = transcript(&app.chat, look, app.now, width, CHAT, around);
        let body = col().key("main").w_full().grow(1.0).min_h(0.0);
        return body
            .children(find_bar(&app.chat, look, CHAT))
            .child(if app.lands_at_once() { talk.instant_changes() } else { talk })
            .child(dock)
            .children(minimap(&app.chat, look, width, CHAT));
    }
    hero::page(app, look, dock, width, high, layer)
}

/// Where a thread came from that another computer handed over. Its conversation begins anew here.
fn moved(app: &App, look: &Look) -> Option<El> {
    let came = app.thread()?.came.as_ref().filter(|it| it.open)?;
    Some(crucible_chat::moved_from(look, &came.from))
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
