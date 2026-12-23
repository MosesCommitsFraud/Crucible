//! How the palette looks. Its measures are those of T3 Code, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size, keycaps, spinner};
use crucible_proto::{Command, Thread, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, El, Icon, KeyEvent, ScrollSpec, Span, SurfaceFit, TextStyle, Transition, Tx, col, el,
    icon, rich, row, text,
};
use rune_kit::TextInput;
use rune_kit::headless::Dialog;

use super::items::{Below, Does, End, Item, Sign, Why};
use super::{Palette, SEARCH, View, adding, hosts, search};
use crate::app::App;
use crate::emblem::{self, emblem};
use crate::field::shown::tick;
use crate::files::EditorKind;
use crate::making;
use crate::others::Thing;
use crate::overview;
use crate::said;
use crate::settings::tiny_balls;
use crate::{dragged, pull, reason, sidebar};

pub const WIDTH: f32 = 576.0;
const HEIGHT: f32 = 420.0;
/// To choose a thread it is smaller.
const NARROW: f32 = 448.0;
const BESIDE: f32 = 16.0;
/// What a line has beside its words: the edges, the picture and the room between.
const AROUND: f32 = 58.0;
const SIGN: f32 = 12.0;
/// One of those to choose an icon from.
const PICTURE: f32 = 32.0;
const STATE: TextStyle = TextStyle::new(10.0, 400.0).lh(14.0);
/// In a narrower window the state of a thread is only a dot.
const WORDS: f32 = 768.0;

/// Where the palette stands, and what it lies on.
pub struct Frame {
    pub surface: El,
    pub wide: f32,
    pub high: f32,
    pub above: f32,
    pub below: f32,
}

/// `room` is the size of the window, and `bar` how high its own buttons reach where it has any.
pub fn frame(look: &Look, widest: f32, room: (f32, f32), bar: f32) -> Frame {
    let (t, glass) = (&look.theme.t, &look.theme.glass);
    let above_bar = if bar > 0.0 { bar + 8.0 } else { 0.0 };
    let (above, below) = if room.0 >= 640.0 {
        let above = (room.1 * 0.25).min(room.1 * 0.9 - HEIGHT).max(room.1 * 0.1);
        (above.max(above_bar), room.1 * 0.1)
    } else {
        let around = (room.1 * 0.04).max(16.0);
        (around.max(above_bar), around)
    };
    let wide = (room.0 - 2.0 * BESIDE).min(widest);
    let high = (room.1 - above - below).min(HEIGHT);
    let edge = if look.theme.dark { Color::WHITE.alpha(0.08) } else { t.foreground.alpha(0.10) };
    let surface = col()
        .w(wide)
        .max_h(high)
        .radius(size::DIALOG_RADIUS)
        .fill(t.background.alpha(glass.fill_alpha))
        .backdrop_blur(glass.sigma)
        .border(1.0, edge);
    let surface = look.theme.kit.elevation.overlay.iter().fold(surface, |it, shade| it.box_shadow(*shade));
    Frame { surface, wide, high, above, below }
}

pub fn palette(app: &App, look: &Look, room: (f32, f32), bar: f32, layer: &mut Vec<El>) {
    let Some(palette) = &app.palette else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let picks = matches!(palette.view(), Some(View::LinkTo(_)));
    let widest = if picks { NARROW } else { WIDTH };
    let Frame { surface, wide, high, above, below } = frame(look, widest, room, bar);
    // Whatever is cut at the round corners has no shadow of its own.
    let inside = col()
        .key("inside")
        .w_full()
        .max_h(high)
        .min_h(0.0)
        .padding(1.0)
        .clip_rounded(size::DIALOG_RADIUS)
        .child(field(app, palette, look))
        .children(summary(app, palette, wide, look))
        .child(lines(app, palette, wide, look))
        .children((!picks).then(|| footer(app, palette, look)));
    Dialog::new("palette")
        .open(true)
        .content_key("palette-dialog")
        .label(if picks { texts.choose_thread } else { texts.palette })
        .on_close(|app: &mut App| app.palette = None)
        .scrim(el().fill(t.backdrop).backdrop_blur(4.0).transition(Transition::opacity()))
        .layer_box(col().px(BESIDE).pt(above).pb(below).items_center())
        .content(surface.transition(Transition::none()).child(inside))
        .build(layer);
}

/// What is typed, after a picture or the way back.
fn field(app: &App, palette: &Palette, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let first = palette.way.is_empty() || palette.alone;
    let wanted = match palette.view() {
        None => texts.palette_find,
        Some(View::Name) => texts.new_project_name,
        Some(View::Address(None)) => texts.clone_address,
        Some(View::Address(Some(host))) => &adding::named(texts.host_address, host.name(), hosts::hint(host)),
        Some(View::Folder | View::Target) => texts.path_of_project,
        Some(View::Rehome(_)) => texts.choose_workspace,
        Some(View::Files) => texts.palette_files,
        Some(View::Pictures(_)) => texts.search_pictures,
        Some(View::Ports) => texts.port_type,
        Some(View::LinkTo(_) | View::LinkedFrom(_)) => texts.find_threads,
        Some(_) => texts.palette_search,
    };
    let mut kit = look.theme.kit.clone();
    kit.c.text_faint = t.muted_foreground;
    let field = TextInput::new(&palette.search)
        .plain()
        .label(texts.palette)
        .placeholder(wanted)
        .text_style(font::UI)
        .width(None)
        .on_edit(|app: &mut App| match &mut app.palette {
            Some(palette) => &mut palette.search,
            None => &mut app.list.search,
        })
        .on_change(|app: &mut App, _| app.palette_typed())
        .on_key_preview(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| app.palette_key(key, texts, tx))
        .build(&kit)
        .key(SEARCH);
    let sign = |glyph, ink| icon(glyph, size::ICON).color(ink).opacity(0.8);
    let lead = if first {
        let glyph = if palette.browses() { &icons::FOLDER_PLUS } else { &icons::SEARCH };
        row().key("sign").ml(1.0).child(sign(glyph, t.muted_foreground)).a11y_hidden()
    } else {
        let back = |app: &mut App, tx: &mut Tx| {
            app.palette_back();
            tx.focus(SEARCH, false);
        };
        row()
            .key("back")
            .mx(-4.0)
            .size(24.0, 24.0)
            .center()
            .radius(size::SMALL_RADIUS)
            .hover(t.accent)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(texts.back)
            .help(texts.back)
            .child(sign(&icons::ARROW_LEFT, t.foreground))
            .on_press(back)
    };
    let submit = palette.writes().then(|| submit(app, palette, look));
    row()
        .key("search")
        .w_full()
        .h(48.0)
        .pl(17.0)
        .pr(9.0)
        .center_y()
        .child(lead)
        .child(row().key("text").ml(-3.0).grow(1.0).min_w(0.0).child(field))
        .children(submit)
}

/// Whether what is written would be a new folder.
fn makes_folder(palette: &Palette) -> bool {
    palette.line.is_none()
        && !matches!(palette.view(), Some(View::Rehome(_)))
        && palette.adding.machine.is_none()
        && palette.browses()
        && palette.place().is_some_and(|it| !it.1)
}

/// Takes what is written, also while a line below is chosen.
fn submit(app: &App, palette: &Palette, look: &Look) -> El {
    let texts = look.texts;
    let words = match (palette.view(), makes_folder(palette)) {
        (Some(View::Name), _) => texts.create,
        (Some(View::Address(Some(_))), _) => texts.look_up,
        (Some(View::Address(None)), _) => texts.go_on,
        (Some(View::Rehome(_)), _) => texts.use_folder,
        (Some(View::Target), false) => texts.clone,
        (Some(View::Target), true) => texts.create_and_clone,
        (_, false) => texts.add,
        (_, true) => texts.create_and_add,
    };
    let modifier = if cfg!(target_os = "macos") { "\u{2318}" } else { texts.key_ctrl };
    let both = format!("{modifier} {}", texts.key_enter);
    let key = if palette.line.is_some() { &both } else { texts.key_enter };
    let help = format!("{words} ({key})");
    let button = Button::new(words).size(Size::Xs).cap(key).enabled(app.can_submit()).help(&help);
    let asks = palette.adding.reaching.is_some();
    let button = if asks { button.before(spinner(look, 14.0, look.theme.t.foreground)) } else { button };
    button.build(look, |app: &mut App, tx: &mut Tx| app.submit_palette(tx)).key("submit")
}

/// What comes of the name, or which repository it is about.
fn summary(app: &App, palette: &Palette, wide: f32, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let typed = palette.search.text.trim();
    let mut host = None;
    let (name, glyph, title, about) = match palette.view()? {
        View::Name => {
            let root = app.projects_folder();
            let about = if typed.is_empty() {
                texts.goes_in.replace("{}", &root.to_string_lossy())
            } else {
                texts.creates.replace("{}", &root.join(typed).to_string_lossy())
            };
            let title = if typed.is_empty() { texts.create_project } else { typed };
            (None, &icons::FOLDER_GIT_2, title.to_owned(), about)
        }
        View::Target => {
            let address = &palette.adding.address;
            let name = making::name_of(making::Kind::Clone, address).unwrap_or_default();
            host = palette.way.iter().find_map(|it| if let View::Address(host) = it.0 { host } else { None });
            (Some(texts.cloned_repository), &icons::LINK, name, address.clone())
        }
        _ => return None,
    };
    let name = name.map(|it| {
        let name = text(it).font(font::SMALL_MEDIUM).color(t.muted_foreground);
        row().key("name").w_full().px(8.0).py(6.0).child(name)
    });
    let about = text(about)
        .key("about")
        .font(font::SMALL)
        .color(t.muted_foreground.alpha(t.muted_foreground.a * 0.85));
    let title = text(title).key("title").font(font::UI).color(t.foreground).truncate().shrink();
    let sign = || icon(glyph, size::ICON).color(t.muted_foreground).a11y_hidden();
    let line = row()
        .key("line")
        .w_full()
        .min_h(32.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .child(host.map_or_else(sign, |it| hosts::mark(it, look)))
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .center_y()
                .child(title)
                .child(about.truncate().shrink().max_w((wide - AROUND) * 0.7)),
        );
    Some(col().key("summary").w_full().px(8.0).pt(8.0).children(name).child(line))
}

/// Why there is nothing to choose from.
fn nothing(app: &App, palette: &Palette, look: &Look) -> String {
    let texts = look.texts;
    let typed = !palette.search.text.trim().is_empty();
    let said = match palette.view() {
        Some(View::Address(None)) => texts.clone_address_first,
        Some(View::Address(Some(host))) => &texts.clone_host_first.replace("{hint}", hosts::hint(host)),
        Some(View::Files) => match app.namable_files() {
            _ if !app.can_mention() => texts.no_project_files,
            None => texts.indexing_files,
            Some(_) if typed => texts.no_matching_files,
            Some(_) => texts.no_files_found,
        },
        Some(View::Pictures(_)) => match palette.pictures {
            None => texts.indexing_project,
            Some(_) if typed => texts.no_matching_pictures,
            Some(_) => texts.no_pictures_found,
        },
        Some(View::Target) => texts.clone_target_first,
        Some(View::LinkTo(_) | View::LinkedFrom(_)) => texts.no_active_threads,
        _ if makes_folder(palette) => texts.creates_folder,
        _ if palette.browses() => texts.no_folders,
        _ if palette.search.text.trim_start().starts_with('>') => texts.palette_no_action,
        _ if palette.asked && palette.words().is_some() => texts.searching_messages,
        _ => texts.palette_nothing,
    };
    said.to_owned()
}

fn lines(app: &App, palette: &Palette, wide: f32, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    if palette.is_reading() {
        let said = text(texts.loading_folders).font(font::UI).color(t.muted_foreground);
        return row().key("reading").w_full().px(16.0).py(12.0).role("status").child(said);
    }
    let groups = search::groups(app, palette, texts);
    let mut children = Vec::new();
    let mut at = 0;
    for (group, it) in groups.into_iter().enumerate() {
        let above = if group > 0 { 6.0 } else { 0.0 };
        if !it.name.is_empty() {
            let name = text(it.name).font(font::SMALL_MEDIUM).color(t.muted_foreground);
            let name = row().w_full().px(8.0).py(6.0).child(name);
            children.push(col().key(format!("name-{group}")).w_full().pt(above).child(name));
        }
        for item in it.items {
            children.push(line(app, item, at, Some(at) == palette.line, wide, look));
            at += 1;
        }
    }
    if at == 0 {
        // Another computer says why a folder cannot be had, and it is not made there either.
        let reason = palette.reason().filter(|_| palette.adding.machine.is_some());
        let said = reason.map_or_else(|| nothing(app, palette, look), |it| reason::said(it, texts));
        let said = text(said).font(font::UI).color(t.muted_foreground);
        children.push(row().key("nothing").w_full().px(8.0).py(32.0).justify_center().child(said));
    }
    let list = col()
        .key("entries")
        .w_full()
        .min_h(0.0)
        .shrink()
        .padding(8.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(24.0)
        .role("listbox")
        .label(texts.palette)
        .children(children);
    // Another list, or another search in it, begins at its top.
    let of = format!("{:?} {}", palette.view(), palette.search.text);
    col().key(of).w_full().min_h(0.0).shrink().child(list)
}

fn line(app: &App, item: Item, at: usize, pointed: bool, wide: f32, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let faint = t.muted_foreground.alpha(t.muted_foreground.a * 0.7);
    let project = |id| app.state.projects.get(&id);
    let sign = match item.sign {
        Sign::Project(id) => project(id).map(|it| emblem(app, it, look, size::ICON)),
        Sign::Glyph(it) => Some(icon(it, size::ICON).color(t.muted_foreground).a11y_hidden()),
        Sign::Host(it) => Some(hosts::mark(it, look)),
        Sign::File(it) => Some(icon(&it.icon, size::ICON).color(it.color(look.theme.dark)).a11y_hidden()),
        Sign::Picture(id, kind) => {
            let path = project(id).map(|it| std::path::Path::new(&it.root).join(&item.key));
            let picture = path.and_then(|it| app.emblems.loaded(&it));
            Some(picture.map_or_else(
                || icon(&kind.icon, size::ICON).color(kind.color(look.theme.dark)).a11y_hidden(),
                |it| {
                    let place = row().size(PICTURE, PICTURE).clip_rounded(4.0).a11y_hidden();
                    place.pixels_fit(it.pixels(), SurfaceFit::Fit)
                },
            ))
        }
    };
    let strong = item.strong.map(|(from, to)| vec![Span::new(from, to).bold()]);
    // What was not looked for is quieter than what was.
    let quiet = item.marks.is_some();
    let marks = |at: usize| {
        let marks = item.marks.iter().flat_map(|it| &it[at]);
        marks.map(|it| Span::new(it.0, it.1).weight(600.0).color(t.foreground)).collect::<Vec<_>>()
    };
    let title = rich(item.title.clone(), strong.unwrap_or_else(|| marks(0)));
    let leads = item.of.and_then(|it| app.state.threads.get(&it)).map(|it| state(app, it, look));
    let ink = if quiet { t.muted_foreground } else { t.foreground };
    let title = title.key("title").font(font::UI).color(ink).truncate().shrink();
    let about = item.about.as_ref().map(|it| {
        let ink = if quiet { t.muted_foreground } else { faint };
        let said = rich(it.clone(), marks(1)).key("about").font(font::SMALL).color(ink).truncate().shrink();
        said.max_w((wide - AROUND) * if quiet { 0.7 } else { 0.45 })
    });
    let first =
        row().key("first").w_full().min_w(0.0).gap(6.0).center_y().children(leads.into_iter().flatten());
    let first = first.child(title).children(about);
    let second = item.below.as_ref().map(|it| below(app, it, faint, look));
    let high = second.is_some();
    let words = col().key("words").grow(1.0).min_w(0.0).child(first).children(second);
    let end = end(app, &item.end, pointed, faint, look);
    let keys = item.shortcut.and_then(|it| app.shortcuts.keycaps(it, texts));
    let opens = matches!(item.does, Does::Open(_))
        .then(|| icon(&icons::CHEVRON_RIGHT, size::ICON).color(faint).mr(-2.0).a11y_hidden());
    let lead = if matches!(item.sign, Sign::Picture(..)) {
        row().key("sign").size(PICTURE, PICTURE).center().children(sign)
    } else {
        col().key("sign").size(size::ICON, 20.0).justify_center().self_start().children(sign)
    };
    let (label, does) = (item.title.clone(), item.does.clone());
    let line = row()
        .key(item.key.clone())
        .w_full()
        .min_h(32.0)
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .radius(size::CONTROL_RADIUS)
        .role("option")
        .label(label)
        .a11y_selected(pointed)
        .child(lead)
        .child(words)
        .children(end)
        .children(keys.map(|it| keycaps(look, &it).key("keys")))
        .children(opens)
        // Only where the pointer moves. A new list may come up below one that rests.
        .on_pointer_move_local(move |app: &mut App, _, _| {
            if !pointed {
                app.point_in_palette(Some(at));
            }
        });
    let line = if high { line.min_h(48.0).center_y() } else { line.center_y() };
    let line = if pointed { line.fill(t.accent) } else { line };
    let line = if let End::Tick(on) = item.end { line.checked(on) } else { line };
    if item.off {
        return line.opacity(0.64).disabled(true);
    }
    let line = match item.of {
        Some(thread) => dragged::out_of_palette(thread, item.title.clone(), line, look),
        None => line,
    };
    line.cursor(Cursor::Pointer).on_press(move |app: &mut App, tx: &mut Tx| {
        app.follow(does.clone(), texts, tx);
    })
}

/// The pull request of a thread, and what happens in it.
fn state(app: &App, thread: &Thread, look: &Look) -> impl Iterator<Item = El> {
    let pull = app.list.pulls.get(&thread.id).map(|it| {
        let (glyph, color, _, label) = pull::signs(it, look);
        icon(glyph, SIGN).key("pull").color(color).role("img").label(label)
    });
    let word = sidebar::state_word(app, thread, look).map(|(said, color)| {
        let dot = row().size(6.0, 6.0).radius(3.0).fill(color);
        let word = (app.wide.get() >= WORDS).then(|| text(said).font(STATE).color(color));
        row().key("state").gap(4.0).center_y().role("img").label(said).child(dot).children(word)
    });
    pull.into_iter().chain(word)
}

fn end(app: &App, end: &End, pointed: bool, faint: Color, look: &Look) -> Option<El> {
    let texts = look.texts;
    let small = |it: &str| text(it.to_owned()).font(font::SMALL).color(faint);
    Some(match end {
        End::Nothing => return None,
        End::When(it) => small(it).key("time"),
        End::Tick(on) => tick(look.theme.dark, *on).key("tick").a11y_hidden(),
        End::Current => small(texts.current).key("current"),
        End::Linked => row()
            .key("linked")
            .gap(8.0)
            .center_y()
            .child(icon(&icons::CHECK, 14.0).color(look.theme.t.foreground).a11y_hidden())
            .child(small(texts.linked)),
        End::Theme(choice, on) => row()
            .key("theme")
            .gap(8.0)
            .center_y()
            .children(on.then(|| small(texts.current).key("current")))
            .child(tiny_balls(app, *choice, look)),
        End::Pin(project, pinned) => {
            if !pinned && !pointed {
                return None;
            }
            let (id, on) = (*project, !pinned);
            let name = app.state.projects.get(project).map(|it| app.title_of(it)).unwrap_or_default();
            let said = if on { texts.pin_it } else { texts.unpin_it }.replace("{}", &name);
            let glyph = if on { &icons::PIN } else { &icons::PIN_OFF };
            Button::sign(glyph, &said)
                .kind(Kind::GhostMuted)
                .size(Size::Xs)
                .help(&said)
                .build(look, move |app: &mut App| {
                    app.run(Command::PinProject { project: id, pinned: on });
                })
                .key("pin")
        }
    })
}

/// What a second line is made of, with dots between.
struct Parts<'a> {
    look: &'a Look,
    faint: Color,
    parts: Vec<El>,
}

impl Parts<'_> {
    fn add(&mut self, part: El) {
        if !self.parts.is_empty() {
            let t = &self.look.theme.t;
            let dot = text("·").font(font::SMALL).color(t.muted_foreground.alpha(t.muted_foreground.a * 0.5));
            self.parts.push(dot.key(format!("dot-{}", self.parts.len())).a11y_hidden());
        }
        self.parts.push(part);
    }

    fn words(&self, key: &str, said: &str) -> El {
        text(said.to_owned()).key(key.to_owned()).font(font::SMALL).color(self.faint).truncate().shrink()
    }

    fn sign(&self, glyph: &'static Icon) -> El {
        icon(glyph, SIGN).color(self.faint).a11y_hidden()
    }

    fn row(self) -> El {
        row().key("below").w_full().h(16.0).min_w(0.0).gap(4.0).center_y().children(self.parts)
    }
}

fn below(app: &App, below: &Below, faint: Color, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let mut parts = Parts { look, faint, parts: Vec::new() };
    match below {
        Below::Place(id, current) => {
            let Some(project) = app.state.projects.get(id) else { return parts.row() };
            if *current {
                parts.add(parts.words("current", texts.current));
            }
            let machine = app.machine_of(Thing::Project(*id));
            parts.add(parts.words("machine", machine.unwrap_or(texts.on_this_machine)));
            parts.add(parts.words("path", &project.root));
            parts.row()
        }
        Below::Thread(id, why) => match why {
            Some(Why { of, text: said }) => found(app, &format!("{of}:"), faint, said, look),
            None => about(app, *id, parts),
        },
        Below::Name(it) => {
            parts.add(parts.words("project", it));
            parts.row()
        }
        Below::Said(said, own) => {
            let (who, ink) = if *own {
                (texts.you_wrote, t.info_foreground)
            } else {
                (texts.agent_wrote, t.success_foreground)
            };
            found(app, who, ink, said, look)
        }
    }
}

/// The project of a thread, its computer, its branch, its agent and whether it is open.
fn about(app: &App, id: ThreadId, mut parts: Parts) -> El {
    let (look, texts) = (parts.look, parts.look.texts);
    let Some(thread) = app.state.threads.get(&id) else { return parts.row() };
    if let Some(project) = overview::project(app, thread) {
        let name = parts.words("project", &project.name);
        let sign = emblem(app, project, look, SIGN);
        parts.add(row().key("in").min_w(0.0).shrink().gap(4.0).center_y().child(sign).child(name));
    }
    let machine = app.machine_of(Thing::Thread(id)).unwrap_or(texts.on_this_machine);
    parts.add(parts.words("machine", machine));
    if let Some(branch) = &thread.branch {
        let sign = parts.sign(&icons::FOLDER_GIT_2);
        let name = parts.words("name", branch);
        parts.add(row().key("branch").min_w(0.0).shrink().gap(4.0).center_y().child(sign).child(name));
    }
    if let Some(account) = app.account_of(thread) {
        let ink = look.theme.t.muted_foreground;
        parts.add(emblem::agent_in(&account.provider, ink, SIGN).opacity(0.7).label(account.name.clone()));
    }
    if app.open == Some(id) {
        parts.add(parts.words("open", texts.current_thread));
    }
    parts.row()
}

/// Where the words are, with who said it or what it is before it.
fn found(app: &App, who: &str, ink: Color, said: &str, look: &Look) -> El {
    let t = &look.theme.t;
    let words = app.palette.as_ref().map_or("", |it| it.search.text.trim());
    let marks = said::marks(words, said).into_iter();
    let spans: Vec<_> = marks.map(|it| Span::new(it.start, it.end).bold().color(t.foreground)).collect();
    let said = rich(said.to_owned(), spans)
        .key("said")
        .font(font::SMALL)
        .color(t.muted_foreground.alpha(t.muted_foreground.a * 0.85))
        .truncate()
        .shrink();
    let who = text(who.to_owned()).key("who").font(font::SMALL).color(ink);
    row().key("below").w_full().h(16.0).min_w(0.0).gap(3.5).center_y().child(who).child(said)
}

/// What the keys do.
fn footer(app: &App, palette: &Palette, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let first = palette.way.is_empty();
    let files = palette.alone;
    let pictures = matches!(palette.view(), Some(View::Pictures(_)));
    let take = match palette.view() {
        Some(View::Files) => Some(texts.take_file),
        Some(View::Pictures(_)) => Some(texts.choose_icon),
        Some(View::Name) if palette.line.is_none() => Some(texts.create),
        Some(View::Address(Some(_))) => Some(texts.look_up),
        Some(View::Address(None)) => Some(texts.go_on),
        // The button beside the path says what comes of it.
        _ if palette.browses() && palette.line.is_none() && app.can_submit() => None,
        _ => Some(texts.select),
    };
    let cap = || {
        row().h(20.0).min_w(20.0).px(4.0).center().radius(size::SMALL_RADIUS).fill(t.foreground.alpha(0.08))
    };
    let arrow = |key: &str, glyph| cap().key(key.to_owned()).child(icon(glyph, SIGN).color(t.foreground));
    let named = |name: &str| {
        cap().key("cap").child(text(name.to_owned()).font(font::SMALL_MEDIUM).color(t.foreground))
    };
    let does = |key: &str, caps: Vec<El>, does: &str| {
        let words = text(does.to_owned()).key("does").font(font::UI_MEDIUM).color(t.muted_foreground);
        row().key(key.to_owned()).gap(4.0).center_y().children(caps).child(words)
    };
    let arrows = vec![arrow("up", &icons::ARROW_UP), arrow("down", &icons::ARROW_DOWN)];
    let back = (!first && !files).then(|| does("back", vec![named(texts.key_backspace)], texts.back));
    let program = EditorKind::Folder.name(texts);
    let images = texts.images;
    let own = (pictures || palette.browses() && palette.adding.machine.is_none()).then(|| {
        let words = texts.open_with.replace("{}", program);
        let words = text(words.clone())
            .key("words")
            .font(font::SMALL_MEDIUM)
            .color(t.muted_foreground)
            .group_color(t.foreground)
            .truncate()
            .shrink()
            .a11y_hidden();
        let label = texts.open_with.replace("{}", program);
        let face = row().key("system").min_w(0.0).shrink().h(24.0).px(8.0).center_y();
        face.hover_group()
            .cursor(Cursor::Pointer)
            .role("button")
            .label(label)
            .keeps_focus()
            .child(words)
            .on_press(move |app: &mut App, tx: &mut Tx| {
                if pictures { app.choose_picture_in_system(images, tx) } else { app.pick_in_system(tx) }
            })
    });
    let looks = (palette.asked && palette.words().is_some()).then(|| {
        text(texts.searching_messages).key("searching").font(font::SMALL_MEDIUM).color(t.muted_foreground)
    });
    row()
        .key("footer")
        .w_full()
        .h(41.0)
        .px(16.0)
        .center_y()
        .justify_between()
        .fill(t.foreground.alpha(0.025))
        .border_sides([1.0, 0.0, 0.0, 0.0], t.foreground.alpha(0.07))
        .child(
            row()
                .key("keys")
                .gap(12.0)
                .center_y()
                .child(does("move", arrows, texts.navigate))
                .children(take.map(|it| does("take", vec![named(texts.key_enter)], it)))
                .children(back)
                .child(does("close", vec![named("Esc")], if first { texts.close } else { texts.back })),
        )
        .children(own)
        .children(looks)
}
